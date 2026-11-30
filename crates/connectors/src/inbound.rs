//! Inbound adapters: the `/connectors` HTTP API, the routes vendors and
//! authorization servers call back on, and the agent tools that discover
//! and add connectors. They speak in apps and servers, never in sources.

/// The authenticated `/connectors` routes.
pub mod axum_router;
/// The public routes vendors and authorization servers redirect to or post.
pub mod callbacks;
/// Shapes the HTTP API sends and receives, and the connector key's string
/// form.
pub mod dto;
/// The `/connectors` routes for an account the caller manages.
pub mod managed;
/// The agent tools that discover connectors and add servers.
pub mod toolset;

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod test;

use crate::domain::models::{Connector, ConnectorKey, Status};
use macro_user_id::user_id::MacroUserIdStr;
use std::pin::Pin;
use std::sync::Arc;

/// A user's connection to an app or server that was just made or removed,
/// as hosts' hooks receive it. It never says which source holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorChange {
    /// Whose connection it is.
    pub user: MacroUserIdStr<'static>,
    /// The app or server.
    pub key: ConnectorKey,
}

/// A host's reaction to a [`ConnectorChange`] (e.g. recording analytics).
/// It runs before the request answers, so it must be quick or spawn.
pub type ConnectorHook =
    Arc<dyn Fn(ConnectorChange) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// One hook that runs each of `hooks` in turn, for a host with more than
/// one reaction to the same change.
pub fn each_of(hooks: Vec<ConnectorHook>) -> ConnectorHook {
    let hooks: Arc<[ConnectorHook]> = hooks.into();
    Arc::new(move |change: ConnectorChange| {
        let hooks = hooks.clone();
        Box::pin(async move {
            for hook in hooks.iter() {
                hook(change.clone()).await;
            }
        })
    })
}

/// How a user's connect finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectOutcome {
    /// The connection is recorded and counts for the user.
    Connected,
    /// The flow ended without a usable connection: recording it or the
    /// exchange failed, or the vendor reported an error.
    Failed,
    /// The user or the vendor declined the authorization.
    Rejected,
}

/// How a user's connect of an app or server finished, as hosts' result
/// hooks receive it (e.g. to tell the user's open apps). It never says which
/// source holds the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectResult {
    /// Whose connect it was.
    pub user: MacroUserIdStr<'static>,
    /// The app or server.
    pub key: ConnectorKey,
    /// How it finished.
    pub outcome: ConnectOutcome,
    /// A short machine code for a failure or rejection (`access_denied`),
    /// never vendor text.
    pub reason: Option<String>,
}

/// A host's reaction to a [`ConnectResult`]. It runs before the request
/// answers, so it must be quick or spawn.
pub type ResultHook =
    Arc<dyn Fn(ConnectResult) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// The reason code for a connect that did not finish.
const REASON_ERROR: &str = "error";
/// The reason code for a declined authorization.
const REASON_ACCESS_DENIED: &str = "access_denied";
/// The reason code for a connect the vendor reported done that Macro could
/// not record.
const REASON_NOT_RECORDED: &str = "not_recorded";
/// The reason code for a connect that recorded a connection the user has
/// turned off.
const REASON_DISABLED: &str = "disabled";
/// The reason code for a connect that recorded a connection whose grant
/// does not work.
const REASON_NEEDS_REAUTH: &str = "needs_reauth";
/// The longest vendor error code passed on as a reason.
const MAX_REASON_LEN: usize = 40;

/// Run `hook`, if any, for each of `keys`, all with `outcome` and `reason`.
async fn report(
    hook: Option<&ResultHook>,
    user: &MacroUserIdStr<'static>,
    keys: &[ConnectorKey],
    outcome: ConnectOutcome,
    reason: Option<&str>,
) {
    let Some(hook) = hook else {
        return;
    };
    for key in keys {
        hook(ConnectResult {
            user: user.clone(),
            key: key.clone(),
            outcome,
            reason: reason.map(str::to_owned),
        })
        .await;
    }
}

/// How a vendor's error code ends a connect: a declined authorization is
/// rejected, anything else failed. The code is passed on only when it is a
/// short `snake_case` word, so no vendor text reaches a hook.
fn ended_with(code: Option<&str>) -> (ConnectOutcome, &str) {
    match code {
        Some("denied" | REASON_ACCESS_DENIED) => (ConnectOutcome::Rejected, REASON_ACCESS_DENIED),
        Some(code)
            if !code.is_empty()
                && code.len() <= MAX_REASON_LEN
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_') =>
        {
            (ConnectOutcome::Failed, code)
        }
        _ => (ConnectOutcome::Failed, REASON_ERROR),
    }
}

/// How a connect that recorded `status` finished: connected only when the
/// connection is usable, else failed, with the status as the reason.
fn recorded(status: Status) -> (ConnectOutcome, Option<&'static str>) {
    match status {
        Status::Connected => (ConnectOutcome::Connected, None),
        Status::Disabled => (ConnectOutcome::Failed, Some(REASON_DISABLED)),
        Status::NeedsReauth => (ConnectOutcome::Failed, Some(REASON_NEEDS_REAUTH)),
        Status::NotConnected => (ConnectOutcome::Failed, Some(REASON_NOT_RECORDED)),
    }
}

/// Tell the hooks how a connect that recorded `connector` finished: the
/// connected hook only when it is usable, the result hook either way.
async fn finish_recorded(
    on_connected: Option<&ConnectorHook>,
    on_result: Option<&ResultHook>,
    user: &MacroUserIdStr<'static>,
    connector: &Connector,
) -> ConnectOutcome {
    let keys = std::slice::from_ref(connector.key());
    let (outcome, reason) = recorded(connector.status());
    if outcome == ConnectOutcome::Connected {
        fire(on_connected, user, keys).await;
    }
    report(on_result, user, keys, outcome, reason).await;
    outcome
}

/// Run `hook`, if any, for each of `keys`.
async fn fire(hook: Option<&ConnectorHook>, user: &MacroUserIdStr<'static>, keys: &[ConnectorKey]) {
    let Some(hook) = hook else {
        return;
    };
    for key in keys {
        hook(ConnectorChange {
            user: user.clone(),
            key: key.clone(),
        })
        .await;
    }
}
