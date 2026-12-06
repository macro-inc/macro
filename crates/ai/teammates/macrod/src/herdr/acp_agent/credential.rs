//! The Macro credential a session's native agent was launched with.
//!
//! A native agent reads its MCP servers, and the session token they carry,
//! once, when it starts. When the session binds again (macrod reconnected,
//! or Macro released and reloaded it), Macro asks for that token
//! (`_session/credential`) and keeps it when it is still the session's, so
//! the running agent's Macro calls keep working. When Macro hands over a
//! different token anyway, the running agent's one no longer works: the
//! session is marked stale (`_session/credential_stale`), and the next Macro
//! prompt relaunches the agent with the new token before it is typed, once
//! the agent is idle. Tokens are never logged.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use agent_client_protocol::schema::v1::SessionId;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use {
    agent_runtime_protocol_core::credential::PresentedCredential,
    agent_runtime_protocol_core::credential::RuntimeCredentialStaleNotification,
    agent_runtime_protocol_core::credential::SESSION_CREDENTIAL_STALE_METHOD,
    agent_runtime_protocol_core::credential::SessionCredentialResponse,
};

use super::{Adapter, Live, RpcError, Session, TuiAgent, agent_name, lock};
use crate::herdr::cli::{AgentStatus, HerdrCli};
use crate::private_file;

#[cfg(test)]
mod test;

/// How long a relaunch waits for the agent to exit after its exit command.
const EXIT_TIMEOUT: Duration = Duration::from_secs(15);
/// Between checks that the agent has exited.
const EXIT_POLL: Duration = Duration::from_millis(250);

/// The private file recording the MCP servers the session's agent was last
/// launched with: written on every launch, so it always describes the
/// agent that runs.
fn launched_path(store: &Path, session: &str) -> PathBuf {
    store.join("mcp").join(format!("{session}.launched.json"))
}

/// Claude Code's MCP config for the session, which agents launched before
/// launch records existed still read.
fn claude_config_path(store: &Path, session: &str) -> PathBuf {
    store.join("mcp").join(format!("{session}.mcp.json"))
}

/// Record the MCP servers a session's agent is about to be launched with.
fn write_launch(store: &Path, session: &str, servers: &[Value]) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    let path = launched_path(store, session);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path.parent().unwrap_or(store))?;
    private_file::write(&path, Value::Array(servers.to_vec()).to_string().as_bytes())
}

/// The token the session's agent was last launched with, if it had one.
pub(super) fn launched_token(store: &Path, session: &str) -> Option<String> {
    if let Ok(bytes) = std::fs::read(launched_path(store, session)) {
        let servers: Vec<Value> = serde_json::from_slice(&bytes).ok()?;
        return bearer(&servers);
    }
    // An agent an older macrod launched: only Claude Code had a file.
    let config: Value =
        serde_json::from_slice(&std::fs::read(claude_config_path(store, session)).ok()?).ok()?;
    single(
        config
            .get("mcpServers")?
            .as_object()?
            .values()
            .filter_map(|server| server.get("headers")?.get("Authorization")?.as_str()),
    )
}

/// The one bearer token the HTTP servers in an ACP `mcpServers` list carry:
/// Macro gives every server it lists the session's token. `None` when none
/// carries one, or they disagree.
pub(super) fn bearer(servers: &[Value]) -> Option<String> {
    single(servers.iter().flat_map(|server| {
        server
            .get("headers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|header| {
                header
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| name.eq_ignore_ascii_case("authorization"))
            })
            .filter_map(|header| header.get("value").and_then(Value::as_str))
    }))
}

fn single<'a>(authorizations: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut token: Option<&str> = None;
    for authorization in authorizations {
        let value = authorization.strip_prefix("Bearer ")?;
        match token {
            Some(seen) if seen != value => return None,
            _ => token = Some(value),
        }
    }
    token.map(str::to_owned)
}

/// The command that ends the native agent, typed at its idle prompt.
fn exit_command(kind: TuiAgent) -> &'static str {
    match kind {
        TuiAgent::Claude => "/exit",
        TuiAgent::Codex => "/quit",
    }
}

impl Adapter {
    /// Record that the session's agent is being launched with the session's
    /// current MCP servers. Whatever launches it, it then holds the current
    /// credential, so a stale mark ends here.
    pub(super) fn record_launch(&self, session: &Session) -> Result<(), RpcError> {
        write_launch(&self.store.0, &session.id, &session.mcp_servers).map_err(|error| {
            RpcError::internal(format!("could not record the agent's launch: {error}"))
        })?;
        if session.credential_stale.swap(false, Ordering::SeqCst) {
            self.report_credential(session);
        }
        Ok(())
    }

    /// `_session/credential`: the token the session's native agent was
    /// launched with, while that agent still runs.
    pub(super) async fn session_credential(&self, params: &Value) -> Result<Value, RpcError> {
        let id = params
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid("missing sessionId"))?;
        let none = || {
            serde_json::to_value(SessionCredentialResponse::default())
                .map_err(|error| RpcError::internal(error.to_string()))
        };
        // Validates the id before it names any file.
        let Ok(record) = self.store.load(id) else {
            return none();
        };
        if record.kind != self.options.kind
            || !self.agent_runs(id, record.native_id.as_deref()).await
        {
            return none();
        }
        serde_json::to_value(SessionCredentialResponse {
            token: launched_token(&self.store.0, id).map(PresentedCredential::new),
        })
        .map_err(|error| RpcError::internal(error.to_string()))
    }

    /// Whether the session's native agent runs. A lookup that fails without
    /// saying the agent is missing counts as running: what runs there is
    /// then left alone.
    async fn agent_runs(&self, session: &str, native_id: Option<&str>) -> bool {
        let Some(herdr) = &self.herdr else {
            return false;
        };
        match herdr.agent_info(&agent_name(session)).await {
            Ok(info) => info
                .session_id
                .as_deref()
                .zip(native_id)
                .is_none_or(|(actual, expected)| actual == expected),
            Err(error) => !error.missing_agent(),
        }
    }

    /// After a load: mark the session stale when its agent runs with a token
    /// other than the one Macro just handed over.
    pub(super) async fn check_credential(&self, session: &Session) {
        let native_id = lock(&session.native_id).clone();
        let stale = self.agent_runs(&session.id, native_id.as_deref()).await
            && launched_token(&self.store.0, &session.id) != bearer(&session.mcp_servers);
        if stale {
            tracing::warn!(
                session = %session.id,
                "the native agent holds a Macro credential the session has replaced; it is relaunched before the next Macro prompt"
            );
        }
        session.credential_stale.store(stale, Ordering::SeqCst);
    }

    /// Tell Macro whether the session's agent holds a replaced credential.
    pub(super) fn report_credential(&self, session: &Session) {
        let notification = RuntimeCredentialStaleNotification {
            session_id: SessionId::new(session.id.clone()),
            stale: session.credential_stale.load(Ordering::SeqCst),
        };
        match serde_json::to_value(notification) {
            Ok(params) => self.send(json!({
                "jsonrpc": "2.0",
                "method": SESSION_CREDENTIAL_STALE_METHOD,
                "params": params,
            })),
            Err(error) => tracing::warn!(%error, "could not report the session's credential"),
        }
    }

    /// Before a Macro prompt is typed: relaunch an idle native agent whose
    /// credential was replaced, so it starts with the session's current one.
    /// An agent that is not idle (a background shell still runs), reports no
    /// status or session id (Codex under herdr-core), or does not exit keeps
    /// running, still stale, and takes the prompt as it is.
    pub(super) async fn refresh_stale_credential(
        self: &Arc<Self>,
        herdr: &HerdrCli,
        session: &Arc<Session>,
        guard: &mut Option<Live>,
        text: &str,
        cancel: &CancellationToken,
    ) -> Result<(), RpcError> {
        if !session.credential_stale.load(Ordering::SeqCst) {
            return Ok(());
        }
        let Some(name) = guard.as_ref().map(|live| live.name.clone()) else {
            return Ok(());
        };
        let span = tracing::info_span!(
            "macrod.herdr.credential_relaunch",
            session_id = %session.id,
            outcome = tracing::field::Empty,
        );
        let result: Result<(), RpcError> = async {
            if lock(&session.native_id).is_none() {
                tracing::Span::current().record("outcome", "no_native_id");
                tracing::warn!(
                    session = %session.id,
                    "the native agent has no resumable session id; it keeps its replaced credential for this prompt"
                );
                return Ok(());
            }
            match herdr.agent_info(&name).await {
                Ok(info) => match info.status {
                    AgentStatus::Idle | AgentStatus::Done => {}
                    AgentStatus::Unknown => {
                        tracing::Span::current().record("outcome", "status_unknown");
                        tracing::warn!(
                            session = %session.id,
                            "the native agent does not report idle status; it keeps its replaced credential for this prompt"
                        );
                        return Ok(());
                    }
                    AgentStatus::Working | AgentStatus::Blocked => {
                        tracing::Span::current().record("outcome", "busy");
                        tracing::warn!(
                            session = %session.id,
                            "the native agent is busy; it keeps its replaced credential for this prompt"
                        );
                        return Ok(());
                    }
                },
                Err(error) => {
                    tracing::Span::current().record("outcome", "status_unavailable");
                    tracing::warn!(
                        session = %session.id,
                        %error,
                        "could not read the native agent's status; it keeps its replaced credential for this prompt"
                    );
                    return Ok(());
                }
            }
            // Disarm `seen_alive` before asking the agent to exit: if this
            // relaunch is cancelled or `launch` fails after the agent exits,
            // `report_if_closed` must not mistake macrod's own exit for a user
            // closing the tab and emit `_session/closed`. If the agent stays
            // running, the next successful poll sets `seen_alive` back to true.
            if let Some(live) = guard.as_mut() {
                live.seen_alive = false;
            }
            herdr
                .prompt_agent(&name, exit_command(self.options.kind))
                .await?;
            if !exited(herdr, &name, cancel).await {
                if cancel.is_cancelled() {
                    tracing::Span::current().record("outcome", "cancelled");
                    return Ok(());
                }
                tracing::Span::current().record("outcome", "still_running");
                tracing::warn!(
                    session = %session.id,
                    "the native agent did not exit; it keeps its replaced credential"
                );
                return Ok(());
            }
            if cancel.is_cancelled() {
                tracing::Span::current().record("outcome", "cancelled");
                return Ok(());
            }
            // Launch before letting go of the old reader: if the launch fails,
            // the next prompt finds the agent missing and relaunches from where
            // the transcript was read up to, instead of replaying it.
            let mut restarted = self.launch(herdr, session, text).await?;
            let Some(old) = guard.take() else {
                return Ok(());
            };
            restarted.path = old.path;
            restarted.cursor = old.cursor;
            restarted.log = old.log;
            restarted.pending = old.pending;
            restarted.turn = old.turn;
            *guard = Some(restarted);
            self.save(session, guard.as_ref())?;
            tracing::Span::current().record("outcome", "relaunched");
            tracing::info!(
                session = %session.id,
                "relaunched the native agent with the session's current Macro credential"
            );
            Ok(())
        }
        .instrument(span.clone())
        .await;
        result.inspect_err(|error| {
            span.record("outcome", "failed");
            tracing::warn!(
                parent: &span,
                session = %session.id,
                error = %error.message,
                "failed to relaunch the native agent with its current Macro credential"
            );
        })
    }
}

/// Whether herdr reports the agent gone within [`EXIT_TIMEOUT`].
async fn exited(herdr: &HerdrCli, name: &str, cancel: &CancellationToken) -> bool {
    let deadline = Instant::now() + EXIT_TIMEOUT;
    while Instant::now() < deadline {
        if herdr
            .agent_info(name)
            .await
            .is_err_and(|error| error.missing_agent())
        {
            return true;
        }
        tokio::select! {
            () = cancel.cancelled() => return false,
            () = tokio::time::sleep(EXIT_POLL) => {}
        }
    }
    false
}
