//! Narrow, owner-authorized session operations for unattended routines.

pub mod models;
mod service;
mod status;

pub use models::*;
pub use service::RoutineSessionsService;

/// The only session operations available to routine execution.
///
/// Preparation and prompting are separate so callers can retain the session id
/// for cleanup. Neither operation is safe to replay after an ambiguous failure:
/// control deduplication covers queued/in-flight actions, not completed actions.
pub trait RoutineSessions: Send + Sync + 'static {
    /// Authorize a selection without provisioning or requiring a live runtime.
    fn validate(
        &self,
        command: ValidateRoutineSession,
    ) -> impl Future<Output = Result<ValidatedRoutineSession, RoutineSessionError>> + Send;

    /// Reauthorize the persona and open an idle session with its selected model.
    fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> impl Future<Output = Result<PreparedRoutineSession, RoutineSessionError>> + Send;

    /// Submit the first prompt once through the normal control pipeline.
    fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send;

    /// Submit the first prompt with an optional `reasoning_effort` (`"low"`,
    /// `"medium"`, `"high"`) configured on the session right before the prompt
    /// runs. Defaults to [`Self::prompt`] when not overridden.
    fn prompt_with_reasoning_effort(
        &self,
        command: PromptRoutineSession,
        reasoning_effort: Option<String>,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send {
        let _ = reasoning_effort;
        self.prompt(command)
    }

    /// Submit a follow-up prompt to an existing session (e.g., `MessageRun` on a
    /// subagent child session) without rejecting already-prompted sessions.
    fn follow_up(
        &self,
        command: PromptRoutineSession,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send {
        let _ = command;
        async { Err(RoutineSessionError::OperationFailed) }
    }

    /// Read the initial action's progress, never the session's latest turn alone.
    fn status(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<RoutineActionStatus, RoutineSessionError>> + Send;

    /// Request a stop; acceptance does not establish that work has stopped.
    fn cancel(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<(), RoutineSessionError>> + Send;

    /// How much the session did so far: content-free counts.
    fn activity(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<RoutineActivity, RoutineSessionError>> + Send {
        let _ = command;
        async { Err(RoutineSessionError::OperationFailed) }
    }

    /// Delete a session the scheduler opened for its owner: a routine's run
    /// (source `routine`), or a draft's background session once its drafter
    /// is done with it (`AgentSession::is_background`). No other session can
    /// be deleted this way.
    fn delete(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<(), RoutineSessionError>> + Send {
        let _ = command;
        async { Err(RoutineSessionError::OperationFailed) }
    }
}

impl<T: RoutineSessions> RoutineSessions for std::sync::Arc<T> {
    fn validate(
        &self,
        command: ValidateRoutineSession,
    ) -> impl Future<Output = Result<ValidatedRoutineSession, RoutineSessionError>> + Send {
        (**self).validate(command)
    }

    fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> impl Future<Output = Result<PreparedRoutineSession, RoutineSessionError>> + Send {
        (**self).prepare(command)
    }

    fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send {
        (**self).prompt(command)
    }

    fn prompt_with_reasoning_effort(
        &self,
        command: PromptRoutineSession,
        reasoning_effort: Option<String>,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send {
        (**self).prompt_with_reasoning_effort(command, reasoning_effort)
    }

    fn follow_up(
        &self,
        command: PromptRoutineSession,
    ) -> impl Future<Output = Result<RoutinePromptAccepted, RoutineSessionError>> + Send {
        (**self).follow_up(command)
    }

    fn status(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<RoutineActionStatus, RoutineSessionError>> + Send {
        (**self).status(command)
    }

    fn cancel(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<(), RoutineSessionError>> + Send {
        (**self).cancel(command)
    }

    fn activity(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<RoutineActivity, RoutineSessionError>> + Send {
        (**self).activity(command)
    }

    fn delete(
        &self,
        command: RoutineSessionAction,
    ) -> impl Future<Output = Result<(), RoutineSessionError>> + Send {
        (**self).delete(command)
    }
}

/// The apps a user has connected, counted as the egress proxy counts them.
pub trait ConnectedApps: Send + Sync + 'static {
    /// Whether the user has a usable connection to every one of `apps`.
    /// Slugs name apps, not stored spellings: an alias (`slack_v2`) is the
    /// app it stands for (`slack`).
    fn all_connected(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        apps: &[&str],
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}
