//! Compose routine operations from the same session, harness, and persona capabilities.

use std::{future::Future, io, sync::Arc, time::Duration};

use bots_core::models::AgentMcpServer;
use macro_user_id::user_id::MacroUserIdStr;
use scheduled_action_core::ports::DraftApps;
use tracing::Instrument as _;
use {
    agent_session_core::routines::ConnectedApps,
    agent_session_core::routines::PrepareRoutineSession,
    agent_session_core::routines::PreparedRoutineSession,
    agent_session_core::routines::PromptRoutineSession,
    agent_session_core::routines::RoutineActionStatus,
    agent_session_core::routines::RoutineActivity,
    agent_session_core::routines::RoutinePromptAccepted,
    agent_session_core::routines::RoutineSessionAction,
    agent_session_core::routines::RoutineSessionError,
    agent_session_core::routines::RoutineSessions,
    agent_session_core::routines::ValidateRoutineSession,
    agent_session_core::routines::ValidatedRoutineSession,
};
use {
    integrations_core::models::ConnectorId, integrations_core::models::ConnectorKey,
    integrations_core::served::Actor, integrations_core::service::ConnectionManagementService,
    integrations_core::service::McpConnectionsService,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_COMMAND_BYTES: usize = 1024 * 1024;

/// Counting sink that stops once serialized JSON exceeds `limit` bytes,
/// avoiding allocating a buffer for oversized commands.
struct BoundedCounter {
    len: usize,
    limit: usize,
}

impl io::Write for BoundedCounter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.len = self.len.saturating_add(buf.len());
        if self.len > self.limit {
            return Err(io::Error::other("command exceeds size limit"));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Returns `true` when `value`'s JSON encoding exceeds `limit` bytes, stopping
/// as soon as the limit is crossed instead of buffering the payload.
pub(crate) fn exceeds_json_limit(value: &impl serde::Serialize, limit: usize) -> bool {
    let mut counter = BoundedCounter { len: 0, limit };
    serde_json::to_writer(&mut counter, value).is_err()
}

fn exceeds_command_limit(command: &impl serde::Serialize) -> bool {
    exceeds_json_limit(command, MAX_COMMAND_BYTES)
}

/// In-process wrapper over [`RoutineSessions`] that enforces per-operation
/// deadlines, rejects oversized prompt commands before dispatch, maps prompt
/// timeouts to [`RoutineSessionError::PromptDeliveryUnknown`], and continues
/// the caller's trace under a content-free `routine_session` child span
/// (without the removed loopback HTTP span or headers).
#[derive(Clone)]
pub struct BoundedRoutineSessions<S> {
    inner: S,
}

impl<S> BoundedRoutineSessions<S> {
    pub fn new(inner: S) -> Self {
        Self { inner }
    }

    async fn run<T>(
        operation: &'static str,
        timeout: Duration,
        on_timeout: RoutineSessionError,
        fut: impl Future<Output = Result<T, RoutineSessionError>>,
    ) -> Result<T, RoutineSessionError> {
        let span = tracing::info_span!("routine_session", operation);
        tokio::time::timeout(timeout, fut)
            .instrument(span)
            .await
            .unwrap_or(Err(on_timeout))
    }
}

impl<S: RoutineSessions> RoutineSessions for BoundedRoutineSessions<S> {
    async fn validate(
        &self,
        command: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        Self::run(
            "validate",
            REQUEST_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.validate(command),
        )
        .await
    }

    async fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> Result<PreparedRoutineSession, RoutineSessionError> {
        Self::run(
            "prepare",
            REQUEST_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.prepare(command),
        )
        .await
    }

    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        // Reject oversized commands before dispatching so huge saved task
        // instructions or trigger context never reach runtime admission.
        if command.prompt.len() >= MAX_COMMAND_BYTES || exceeds_command_limit(&command) {
            return Err(RoutineSessionError::InvalidCommand);
        }
        // Cancellation of a timed-out future cannot undo already-admitted work:
        // report delivery as unknown so callers never replay the prompt.
        Self::run(
            "prompt",
            REQUEST_TIMEOUT,
            RoutineSessionError::PromptDeliveryUnknown,
            self.inner.prompt(command),
        )
        .await
    }

    async fn prompt_with_reasoning_effort(
        &self,
        command: PromptRoutineSession,
        reasoning_effort: Option<String>,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        if command.prompt.len() >= MAX_COMMAND_BYTES || exceeds_command_limit(&command) {
            return Err(RoutineSessionError::InvalidCommand);
        }
        Self::run(
            "prompt",
            REQUEST_TIMEOUT,
            RoutineSessionError::PromptDeliveryUnknown,
            self.inner
                .prompt_with_reasoning_effort(command, reasoning_effort),
        )
        .await
    }

    async fn follow_up(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        if command.prompt.len() >= MAX_COMMAND_BYTES || exceeds_command_limit(&command) {
            return Err(RoutineSessionError::InvalidCommand);
        }
        Self::run(
            "follow_up",
            REQUEST_TIMEOUT,
            RoutineSessionError::PromptDeliveryUnknown,
            self.inner.follow_up(command),
        )
        .await
    }

    async fn status(
        &self,
        command: RoutineSessionAction,
    ) -> Result<RoutineActionStatus, RoutineSessionError> {
        Self::run(
            "status",
            SNAPSHOT_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.status(command),
        )
        .await
    }

    async fn cancel(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        Self::run(
            "cancel",
            SNAPSHOT_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.cancel(command),
        )
        .await
    }

    async fn activity(
        &self,
        command: RoutineSessionAction,
    ) -> Result<RoutineActivity, RoutineSessionError> {
        Self::run(
            "activity",
            SNAPSHOT_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.activity(command),
        )
        .await
    }

    async fn delete(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        Self::run(
            "delete",
            SNAPSHOT_TIMEOUT,
            RoutineSessionError::OperationFailed,
            self.inner.delete(command),
        )
        .await
    }
}

/// The apps a user has connected, counted as chat and the egress proxy
/// count them: the connections the rules leave usable.
pub struct RoutineConnectedApps<S> {
    connectors: Arc<S>,
}

impl<S> Clone for RoutineConnectedApps<S> {
    fn clone(&self) -> Self {
        Self {
            connectors: Arc::clone(&self.connectors),
        }
    }
}

impl<S> RoutineConnectedApps<S>
where
    S: McpConnectionsService + ConnectionManagementService,
{
    /// Count `connectors`' answers.
    pub fn new(connectors: Arc<S>) -> Self {
        Self { connectors }
    }

    /// `user`'s usable app connections, by app and display name. Servers
    /// added by URL are not apps a routine can name.
    async fn usable(&self, user: &MacroUserIdStr<'static>) -> anyhow::Result<Vec<AgentMcpServer>> {
        let connections = self
            .connectors
            .connections(user, Actor::User)
            .await
            .map_err(|error| anyhow::anyhow!("could not list connections: {error:?}"))?;
        Ok(connections
            .handles()
            .filter_map(|handle| match handle.key() {
                ConnectorKey::App(app) => Some(AgentMcpServer {
                    app_slug: app.as_str().to_owned(),
                    server_name: handle.name().to_owned(),
                }),
                ConnectorKey::Server(_) => None,
            })
            .collect())
    }
}

impl<S> RoutineConnectedApps<S>
where
    S: McpConnectionsService + ConnectionManagementService,
{
    /// The canonical slugs of `user`'s usable app connections.
    pub async fn connected_app_slugs(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> anyhow::Result<Vec<String>> {
        Ok(self
            .usable(user)
            .await?
            .into_iter()
            .map(|app| app.app_slug)
            .collect())
    }
}

impl<S> ConnectedApps for RoutineConnectedApps<S>
where
    S: McpConnectionsService + ConnectionManagementService,
{
    /// Compared as apps, not strings: a routine saved with an alias
    /// (`slack_v2`) requires the app the connections answer under (`slack`),
    /// and one saved with a legacy product id (`google_drive`) requires its
    /// integration (`google`). A slug that names no app is never connected.
    async fn all_connected(
        &self,
        user: &MacroUserIdStr<'static>,
        apps: &[&str],
    ) -> anyhow::Result<bool> {
        let connected: Vec<ConnectorId> = self
            .usable(user)
            .await?
            .iter()
            .filter_map(|app| ConnectorId::parse(&app.app_slug).ok())
            .collect();

        Ok(apps
            .iter()
            .all(|slug| ConnectorId::from_legacy(slug).is_ok_and(|app| connected.contains(&app))))
    }
}

/// The same connections, as the apps a routine's draft may require.
#[async_trait::async_trait]
impl<S> DraftApps for RoutineConnectedApps<S>
where
    S: McpConnectionsService + ConnectionManagementService,
{
    async fn connected(
        &self,
        owner: &MacroUserIdStr<'static>,
    ) -> anyhow::Result<Vec<AgentMcpServer>> {
        self.usable(owner).await
    }

    /// The catalog apps among `apps`: once connected, through whichever
    /// source counts for the owner, each is an app the owner's routines
    /// count as connected.
    async fn requirable(
        &self,
        _owner: &MacroUserIdStr<'static>,
        apps: Vec<AgentMcpServer>,
    ) -> anyhow::Result<Vec<AgentMcpServer>> {
        let mut requirable = Vec::with_capacity(apps.len());
        for mut app in apps {
            // Required as its integration: a product is never connected on
            // its own.
            let Ok(id) = ConnectorId::from_legacy(&app.app_slug) else {
                continue;
            };
            if requirable
                .iter()
                .any(|kept: &AgentMcpServer| kept.app_slug == id.as_str())
            {
                continue;
            }
            app.app_slug = id.as_str().to_owned();
            let connectable = self
                .connectors
                .connectable(&id)
                .await
                .map_err(|error| anyhow::anyhow!("could not read the catalog: {error:?}"))?;
            if connectable {
                requirable.push(app);
            }
        }
        Ok(requirable)
    }
}

#[cfg(test)]
mod test;
