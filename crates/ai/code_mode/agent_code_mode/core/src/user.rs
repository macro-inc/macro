//! Authenticated MCP code execution, optionally attributed to a managed session.
use super::{
    CodeModeError, CodeModeKind, CodeModeKinds, ExecutionActivity, ExecutionId, ExecutionIdentity,
    ExecutionPermission, ExecutionStatus, ExecutionTurns, PERMISSIONS_ONLY_PROGRAM,
    PERMISSIONS_UNAVAILABLE, PermissionGate, Program, ProgramRequest,
    service::{Reviews, settle, settle_unrun, validate_request, validate_sdk},
    session_code_mode_kind,
};
use agent_session_core::model::{AgentSession, AgentSessionId};
use ai_toolset::ToolCaller;
use async_trait::async_trait;
use code_execution_core::{ContextShape, ExecuteRequest, ProgramExecutor, RunEnvironment};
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
    /// `gated` marks a run the permission gate let through (it carries the
    /// signed `permission_gated` claim).
    async fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        session: Option<uuid::Uuid>,
        gated: bool,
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
    /// What the permission gate decided, for a managed session's
    /// permissions program; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<ExecutionPermission>,
}

/// The managed agent sessions a public-MCP run can be attributed to.
// `async_trait`: held as `Arc<dyn ManagedSessions>`.
#[async_trait]
pub trait ManagedSessions: Send + Sync + 'static {
    /// The session, or `None` when there is none with this id.
    async fn session(&self, id: AgentSessionId) -> Result<Option<AgentSession>, CodeModeError>;
}

/// Agent permissions on the public MCP, for runs attributed to a managed
/// session (macrod and other egress-routed agents): the same per-turn kind
/// and gate as the session's own code mode. Runs with no session are never
/// gated.
pub struct UserPermissions {
    /// The attributed session's row.
    pub sessions: Arc<dyn ManagedSessions>,
    /// The attributed session's running turn.
    pub turns: Arc<dyn ExecutionTurns>,
    /// Each turn's code-mode kind, shared with the session's code mode.
    pub kinds: Arc<dyn CodeModeKinds>,
    /// The gate; absent until it is wired, when a permissions program is
    /// refused.
    pub gate: Option<Arc<PermissionGate>>,
}

/// What a user-scoped permissions program's `main` receives: only the SDK
/// and its module, typed as Macro's SDK language.
const USER_SDK_PROGRAM: ContextShape = ContextShape {
    session: false,
    execution: false,
    sdk_language: true,
};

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

    /// The code-mode kind a run by `user` attributed to `session` is held
    /// to: TypeScript with no session, or where agent permissions don't
    /// apply.
    async fn code_mode_kind(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Option<uuid::Uuid>,
    ) -> CodeModeKind {
        let _ = (user, session);
        CodeModeKind::TypeScript
    }
}

/// User-scoped code mode over an executor whose admission bounds its own traffic.
pub struct UserCodeModeService {
    executor: Arc<dyn ProgramExecutor>,
    credentials: Arc<dyn UserExecutionCredentials>,
    programs: Arc<dyn UserPrograms>,
    permissions: Option<UserPermissions>,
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
            permissions: None,
        }
    }

    /// Hold runs attributed to a managed session to its turn's code-mode
    /// kind, and gate its permissions programs.
    #[must_use]
    pub fn with_permissions(mut self, permissions: UserPermissions) -> Self {
        self.permissions = Some(permissions);
        self
    }

    /// The attributed session and its turn's kind; `None` with no session,
    /// no permissions wiring, no such session, or when agent permissions
    /// are off for `user`.
    ///
    /// A managed session's credential acts as its owner only, so `user` is
    /// the owner: a turn that is TypeScript (settled with the owner's flag
    /// off, and kept for the rest of the turn) runs as before agent
    /// permissions, without reading the session's row.
    async fn session_kind(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Option<uuid::Uuid>,
    ) -> Result<Option<(&UserPermissions, AgentSession, CodeModeKind)>, CodeModeError> {
        let (Some(session), Some(permissions)) = (session, &self.permissions) else {
            return Ok(None);
        };
        let session = AgentSessionId::new_from_uuid(session);
        if permissions.kinds.code_mode_kind(session, user).await == CodeModeKind::TypeScript {
            return Ok(None);
        }
        let Some(row) = permissions.sessions.session(session).await? else {
            return Ok(None);
        };
        let kind = session_code_mode_kind(permissions.kinds.as_ref(), &row).await;
        Ok(Some((permissions, row, kind)))
    }

    /// A permissions program attributed to `session`: the session gate's
    /// steps, held in that session, run with the user's credential.
    #[tracing::instrument(
        name = "agent_permissions.gate",
        skip_all,
        fields(
            execution_id = tracing::field::Empty,
            methods = tracing::field::Empty,
            outcome = tracing::field::Empty,
            approval_id = tracing::field::Empty,
            audit_called = tracing::field::Empty,
            audit_unapproved = tracing::field::Empty,
            audit_unwatched = tracing::field::Empty,
        )
    )]
    async fn execute_permissions(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        permissions: &UserPermissions,
        session: AgentSession,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<UserExecutionReceipt, CodeModeError> {
        let span = tracing::Span::current();
        let Program::Sdk(program) = request.program else {
            return Err(CodeModeError::Invalid(PERMISSIONS_ONLY_PROGRAM.into()));
        };
        let gate = permissions
            .gate
            .clone()
            .ok_or_else(|| CodeModeError::Invalid(PERMISSIONS_UNAVAILABLE.into()))?;
        validate_sdk(&program, request.timeout_ms)?;
        let owner = session
            .owner_user()
            .map_err(|_| CodeModeError::Forbidden)?
            .clone();
        let execution_id = ExecutionId::mint();
        span.record("execution_id", tracing::field::display(execution_id));
        let turn = permissions.turns.active(session.id).await.ok().flatten();
        let identity = ExecutionIdentity {
            execution: execution_id,
            acting_as: ai_toolset::actor::ToolActor::Requester,
            session: session.id,
            conversation: session.conversation_id(),
            owner,
            agent_id: session.bot_id,
            // Only a hold reads the turn, and a run with none is never held.
            turn: turn.unwrap_or_default(),
        };
        let stopped = |stop: super::gate::GateStop| {
            span.record("outcome", stop.outcome);
            UserExecutionReceipt {
                execution_id,
                status: ExecutionStatus::Failed,
                activity: Vec::new(),
                activity_truncated: false,
                result: None,
                error: Some(stop.error),
                permission: stop.permission,
            }
        };
        let methods = match gate.analyze(&program).await {
            Ok(methods) => methods,
            Err(stop) => return Ok(stopped(stop)),
        };
        span.record("methods", methods.len());
        // The analyzer's method set: what the run's backstop audits against.
        let approved: std::collections::BTreeSet<_> = methods.iter().cloned().collect();
        // Type-checked after the analyzer, before anyone is asked or a
        // credential is minted.
        if let Err(outcome) = self
            .executor
            .check_program(
                &program.request(request.timeout_ms),
                USER_SDK_PROGRAM,
                cancel.clone(),
            )
            .await
        {
            span.record("outcome", "type_errors");
            let (status, result, error) = settle_unrun(outcome, Reviews::Rejected);
            return Ok(UserExecutionReceipt {
                execution_id,
                status,
                activity: Vec::new(),
                activity_truncated: false,
                result,
                error,
                permission: None,
            });
        }
        let asked = match gate.resolve(&identity, methods).await {
            Ok(admitted) => admitted.asked,
            // This host lists no ShowPermissions or ChangePermissions to
            // point the agent at.
            Err(Ok(mut stop)) => {
                if let Some(super::gate::ExecutionPermission::Blocked { methods }) =
                    &stop.permission
                {
                    stop.error = super::gate::blocked_text_outside_macro(methods);
                }
                return Ok(stopped(stop));
            }
            Err(Err(error)) => return Err(error),
        };
        let mut permission = None;
        if !asked.is_empty() {
            // Held in the session, so its owner answers on the card in
            // Macro; with no turn there, nobody can be asked.
            let Some(turn) = turn else {
                return Ok(stopped(super::gate::unheld(&asked)));
            };
            match gate.hold(&identity, &program, &asked, &cancel).await {
                Ok((allowed, approval_id)) => {
                    if let Some(id) = approval_id {
                        span.record("approval_id", id.as_str());
                    }
                    permission = Some(allowed);
                }
                Err(Ok(stop)) => return Ok(stopped(stop)),
                Err(Err(error)) => return Err(error),
            }
            if permissions.turns.active(session.id).await.ok().flatten() != Some(turn) {
                return Ok(stopped(super::gate::turn_ended(
                    identity.owner.email_str(),
                    &asked,
                )));
            }
        }
        span.record(
            "outcome",
            if asked.is_empty() { "allowed" } else { "asked" },
        );
        let environment = self
            .credentials
            .issue(user, caller, Some(session.id.as_uuid()), true)
            .await?;
        // The deadline starts now, after any hold.
        let (progress, updates) = tokio::sync::mpsc::channel(512);
        let execution = gate.runner.run(
            &program,
            &approved,
            request.timeout_ms,
            environment,
            cancel.child_token(),
            progress,
        );
        let ((outcome, audit), activity, truncated) = observe(execution, updates).await;
        super::gate::record_audit(&span, audit.as_ref());
        let (status, result, error) = settle(outcome, Reviews::Rejected);
        Ok(UserExecutionReceipt {
            execution_id,
            status,
            activity,
            activity_truncated: truncated,
            result,
            error,
            permission,
        })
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
            // Outside a permissions turn only one with no module runs; a
            // module needs a gated run's worker.
            Program::Sdk(program) if program.module.is_none() => Ok(program.sdk),
            Program::Sdk(_) => Err(CodeModeError::Invalid(
                super::TYPESCRIPT_ONLY_PROGRAM.into(),
            )),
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
        if let Some((permissions, row, CodeModeKind::Permissions)) =
            self.session_kind(user, session).await?
        {
            return self
                .execute_permissions(user, caller, permissions, row, request, cancel)
                .await;
        }
        let span = tracing::Span::current();
        let execution_id = ExecutionId::mint();
        span.record("execution_id", tracing::field::display(execution_id));
        if let Program::Revision(revision) = &request.program {
            span.record(
                "revision_of",
                tracing::field::display(revision.execution_id),
            );
        }
        // An `sdk` program with no module, from a client whose tool list
        // predates its owner's flag going off: checked and run as Macro's
        // SDK language, ungated like any program here.
        let sdk_language =
            matches!(&request.program, Program::Sdk(program) if program.module.is_none());
        let request = ExecuteRequest {
            source: self.module(user, request.program).await?,
            timeout_ms: request.timeout_ms,
            module: None,
            approved_methods: None,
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
            .check_program(
                &request,
                if sdk_language {
                    USER_SDK_PROGRAM
                } else {
                    ContextShape::default()
                },
                cancel.clone(),
            )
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
                permission: None,
            });
        }
        let mut environment = self.credentials.issue(user, caller, session, false).await?;
        environment.sdk_language = sdk_language;
        let (progress, updates) = tokio::sync::mpsc::channel(512);
        let execution = self.executor.execute_program_with_progress(
            request,
            environment,
            cancel.child_token(),
            progress,
        );
        let (outcome, activity, truncated) = observe(execution, updates).await;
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
            permission: None,
        })
    }

    async fn code_mode_kind(
        &self,
        user: &MacroUserIdStr<'static>,
        session: Option<uuid::Uuid>,
    ) -> CodeModeKind {
        match self.session_kind(user, session).await {
            Ok(Some((_, _, kind))) => kind,
            Ok(None) => CodeModeKind::TypeScript,
            Err(error) => {
                tracing::warn!(error = %error, "could not read a managed session's code-mode kind");
                CodeModeKind::TypeScript
            }
        }
    }
}

/// Wait for `execution`, folding its advisory progress into activity.
async fn observe<Ended>(
    execution: impl std::future::Future<Output = Ended>,
    mut updates: tokio::sync::mpsc::Receiver<Value>,
) -> (Ended, Vec<ExecutionActivity>, bool) {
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
    (outcome, activity, truncated)
}

#[cfg(test)]
mod test;
