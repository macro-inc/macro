//! Authenticated MCP code execution, optionally attributed to a managed session.
use super::{
    CodeModeError, ExecutionActivity, ExecutionId, ExecutionStatus, Program, ProgramRequest,
    service::{Reviews, settle, settle_unrun, validate_request},
};
use ai_toolset::ToolCaller;
use async_trait::async_trait;
use code_execution::domain::{
    ContextShape, ExecuteRequest, Language, ProgramExecutor, RunEnvironment,
};
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Mint a short-lived credential for the user a run acts as.
#[async_trait]
pub trait UserExecutionCredentials: Send + Sync + 'static {
    /// The user and caller come from the authenticated request, never from
    /// generated code; an agent caller's SDK writes are attributed to it.
    async fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        session: Option<uuid::Uuid>,
    ) -> Result<RunEnvironment, CodeModeError>;
}

/// The modules user runs ran, kept a while under the user so a later call
/// can revise one instead of sending it again. Not a journal: nothing else
/// about a run is kept.
#[async_trait]
pub trait UserPrograms: Send + Sync + 'static {
    /// Keep the module an execution runs, for the user it runs as.
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        module: &str,
    ) -> Result<(), CodeModeError>;
    /// The module this user's execution ran; absent once it has expired, and
    /// for another user's execution.
    async fn get(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
    ) -> Result<Option<String>, CodeModeError>;
}

/// Outcome returned to the caller without a saved execution journal.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserExecutionReceipt {
    /// Names this run's module to a later call's `revise`.
    pub execution_id: ExecutionId,
    /// How the program ended.
    pub status: ExecutionStatus,
    /// Observed SDK operations, without arguments or responses.
    pub activity: Vec<ExecutionActivity>,
    /// More SDK operations ran than the activity list records.
    pub activity_truncated: bool,
    /// Only the value explicitly returned by the program.
    pub result: Option<Value>,
    /// Safe failure text, when execution did not succeed.
    pub error: Option<String>,
}

/// Run a program as the authenticated user, with optional session attribution
/// but no execution journal or reviews. Only the module is kept, for revisions.
#[async_trait]
pub trait UserCodeMode: Send + Sync + 'static {
    /// Execute and wait for the outcome. Cancelling stops the process; completed
    /// API writes stand.
    async fn execute(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        session: Option<uuid::Uuid>,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<UserExecutionReceipt, CodeModeError>;
}

/// User-scoped code mode over an executor whose admission bounds its own traffic.
pub struct UserCodeModeService {
    executor: Arc<dyn ProgramExecutor>,
    credentials: Arc<dyn UserExecutionCredentials>,
    programs: Arc<dyn UserPrograms>,
}

impl UserCodeModeService {
    /// Bind the executor, credential issuer and program store once at startup.
    pub fn new(
        executor: Arc<dyn ProgramExecutor>,
        credentials: Arc<dyn UserExecutionCredentials>,
        programs: Arc<dyn UserPrograms>,
    ) -> Self {
        Self {
            executor,
            credentials,
            programs,
        }
    }

    /// The module a program names: its own source, or the module an earlier
    /// execution of the same user ran with the revision's edits applied.
    /// Another user's execution reads as missing.
    async fn module(
        &self,
        user: &MacroUserIdStr<'static>,
        program: Program,
    ) -> Result<String, CodeModeError> {
        match program {
            Program::Source(source) => Ok(source),
            Program::Revision(revision) => {
                let Some(earlier) = self.programs.get(user, revision.execution_id).await? else {
                    return Err(CodeModeError::Invalid(format!(
                        "There is no execution {} of yours to revise; programs are kept for a day. Nothing ran. Send the whole program as source.",
                        revision.execution_id
                    )));
                };
                revision.apply(&earlier)
            }
        }
    }
}

#[async_trait]
impl UserCodeMode for UserCodeModeService {
    #[tracing::instrument(
        name = "code_mode.user_execution",
        skip_all,
        fields(
            execution_id = tracing::field::Empty,
            revision_of = tracing::field::Empty,
            source_bytes = tracing::field::Empty,
            timeout_ms = request.timeout_ms,
            status = tracing::field::Empty,
            activity = tracing::field::Empty,
        ),
        err
    )]
    async fn execute(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        session: Option<uuid::Uuid>,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        let span = tracing::Span::current();
        let execution_id = ExecutionId::mint();
        span.record("execution_id", tracing::field::display(execution_id));
        if let Program::Revision(revision) = &request.program {
            span.record(
                "revision_of",
                tracing::field::display(revision.execution_id),
            );
        }
        // A user run is a TypeScript module; JS tools programs run only in
        // an agent session, where the permission gate checks them.
        if request.language != Language::Javascript || request.module.is_some() {
            return Err(CodeModeError::Invalid(
                "This ExecuteCode runs TypeScript modules only; nothing ran.".into(),
            ));
        }
        let request = ExecuteRequest {
            source: self.module(user, request.program).await?,
            timeout_ms: request.timeout_ms,
            language: Language::Javascript,
            module: None,
        };
        span.record("source_bytes", request.source.len());
        validate_request(&request)?;
        // Kept before the type check, so a program that fails it can be
        // revised too. Without it the run still goes ahead; only a later
        // revision of it is refused, asking for the whole program.
        if let Err(error) = self
            .programs
            .save(user, execution_id, &request.source)
            .await
        {
            tracing::warn!(error = %error, "user code execution module not kept for revision");
        }
        // A program with type errors stops here, before a credential is
        // minted for it. The program gets no session or execution handle.
        if let Err(outcome) = self
            .executor
            .check_program(&request, ContextShape::default(), cancel.clone())
            .await
        {
            let (status, result, error) = settle_unrun(outcome, Reviews::Rejected);
            span.record("status", tracing::field::debug(status));
            return Ok(UserExecutionReceipt {
                execution_id,
                status,
                activity: Vec::new(),
                activity_truncated: false,
                result,
                error,
            });
        }
        let environment = self.credentials.issue(user, caller, session).await?;
        let (progress, mut updates) = tokio::sync::mpsc::channel(512);
        let execution = self.executor.execute_program_with_progress(
            request,
            environment,
            cancel.child_token(),
            progress,
        );
        tokio::pin!(execution);
        let mut activity = Vec::new();
        let mut truncated = false;
        let mut progress_open = true;
        let outcome = loop {
            tokio::select! {
                outcome = &mut execution => break outcome,
                update = updates.recv(), if progress_open => match update {
                    Some(value) => super::activity::observe(&mut activity, &mut truncated, value),
                    None => progress_open = false,
                },
            }
        };
        while let Ok(value) = updates.try_recv() {
            super::activity::observe(&mut activity, &mut truncated, value);
        }
        super::activity::finish(&mut activity);
        let (status, result, error) = settle(outcome, Reviews::Rejected);
        span.record("status", tracing::field::debug(status));
        span.record("activity", activity.len());
        Ok(UserExecutionReceipt {
            execution_id,
            status,
            activity,
            activity_truncated: truncated,
            result,
            error,
        })
    }
}

#[cfg(test)]
mod test;
