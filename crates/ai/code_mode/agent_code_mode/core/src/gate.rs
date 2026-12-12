//! The permission gate in front of a [`CodeModeKind::Permissions`] program:
//! analyze its `sdk` for the SDK methods it may call, resolve each against
//! the agent's policy, then refuse it (any deny), hold it for the session
//! owner (any ask) or let it run. Nothing runs and no credential is minted
//! before the gate lets it through; the service ([`super::CodeModeService`])
//! runs the steps in that order.
//!
//! The analyzer, catalog, policies, holds and runner are ports: the real
//! `agent_language` analyzer, `sdk_catalog` table, `agent_permissions`
//! policy store and `code_execution` two-piece runtime plug in here, and the
//! tests use in-memory fakes.

use std::collections::BTreeSet;
use std::sync::Arc;

use agent_session_core::model::{AgentSession, AgentSessionId, SessionSource};
use async_trait::async_trait;
use code_execution_core::{ExecuteRequest, MethodAudit, Outcome, ProgramExecutor, RunEnvironment};
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use super::permissions::{
    AgentPolicies, Kind, Level, MethodCatalog, MethodInfo, MethodKey, PermissionState,
};
use super::{CodeModeError, ExecutionId, ExecutionIdentity};

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod test;

/// The PostHog flag that turns agent permissions on for a session owner.
/// Read once per turn ([`super::CodeModeKinds`]); unreadable counts as off.
pub use agent_permissions_core::AGENT_PERMISSIONS_FLAG;

/// What a session's turn offers its agent, resolved once per (session,
/// turn) from the owner's [`AGENT_PERMISSIONS_FLAG`] and handed to every
/// surface: the system prompt, the code-mode tools' schemas and texts,
/// whether the permission tools are listed, and `ExecuteCode`, which
/// refuses a call of the other shape. No surface reads the flag itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeModeKind {
    /// Flag off: a type-checked TypeScript module with the whole SDK, which
    /// the agent's permissions don't check. Every surface is exactly as on
    /// main.
    TypeScript,
    /// Flag on: an `sdk` program the gate analyzes and checks against the
    /// agent's permissions before it runs, with an optional `module`.
    Permissions,
}

/// What an `sdk` program may call, as the analyzer read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Every SDK method it may call, keyed as policies are (`Task.rename`).
    pub methods: BTreeSet<MethodKey>,
    /// The `module.<name>(...)` functions it calls.
    pub module_functions: BTreeSet<String>,
}

/// One reason an `sdk` program can't be analyzed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// The agent-facing text: location, what is wrong, how to write it.
    pub rendered: String,
}

/// Reads an `sdk` program for the SDK methods it may call. Real:
/// `agent_language::analyze` over the SDK kind table, off the async runtime
/// (a wide program takes CPU time no runtime worker should spend).
// `async_trait`: the gate holds it as `Arc<dyn SdkAnalyzer>`.
#[async_trait]
pub trait SdkAnalyzer: Send + Sync + 'static {
    /// The methods the program may call, or why it can't be read.
    async fn analyze(&self, sdk: &str) -> Result<Analysis, Vec<Diagnostic>>;
}

/// A [`CodeModeKind::Permissions`] program: the analyzed `sdk`, a module
/// exporting `main` and the only code that touches Macro, and an optional
/// untrusted `module` it calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkProgram {
    /// The program in the SDK language: a module exporting `main`.
    pub sdk: String,
    /// Plain TypeScript the program calls as `module.<name>(...)`.
    pub module: Option<String>,
}

/// Runs a checked [`SdkProgram`]. Real: [`ExecutorSdkRunner`], the
/// two-piece runtime in `crates/ai/code_mode/code_execution`.
// `async_trait`: the service holds it as `Arc<dyn SdkRunner>`.
#[async_trait]
pub trait SdkRunner: Send + Sync + 'static {
    /// Run `program` with `environment`'s credential; the outcome is the
    /// same `{data, reviews, images}` result a TypeScript program returns.
    /// `approved` is the analyzer's method set: the run audits every SDK
    /// call against it (never blocking) and returns what it saw.
    async fn run(
        &self,
        program: &SdkProgram,
        approved: &BTreeSet<MethodKey>,
        timeout_ms: u64,
        environment: RunEnvironment,
        cancel: CancellationToken,
        progress: tokio::sync::mpsc::Sender<serde_json::Value>,
    ) -> (Outcome, Option<MethodAudit>);
}

/// Runs a checked [`SdkProgram`] on code execution's two-piece runtime:
/// `sdk` is the program module (in the trusted realm with the SDK) and
/// `module` runs in its credential-less worker.
pub struct ExecutorSdkRunner(pub Arc<dyn ProgramExecutor>);

#[async_trait]
impl SdkRunner for ExecutorSdkRunner {
    async fn run(
        &self,
        program: &SdkProgram,
        approved: &BTreeSet<MethodKey>,
        timeout_ms: u64,
        mut environment: RunEnvironment,
        cancel: CancellationToken,
        progress: tokio::sync::mpsc::Sender<serde_json::Value>,
    ) -> (Outcome, Option<MethodAudit>) {
        // Checked, should the run check it again, as the SDK language.
        environment.sdk_language = true;
        let mut request = program.request(timeout_ms);
        request.approved_methods = Some(
            approved
                .iter()
                .map(|method| method.as_str().to_owned())
                .collect(),
        );
        self.0
            .execute_program_audited(request, environment, cancel, Some(progress))
            .await
    }
}

impl SdkProgram {
    /// What code execution checks and runs for it.
    pub fn request(&self, timeout_ms: u64) -> ExecuteRequest {
        ExecuteRequest {
            source: self.sdk.clone(),
            timeout_ms,
            module: self.module.clone(),
            approved_methods: None,
        }
    }
}

/// Whether `session`'s turns resolve their kind from the owner's flag: only
/// a person's conversations. A routine's unattended run and an unseen
/// background session (a routine draft) keep TypeScript whatever the flag.
pub fn permissions_apply(session: &AgentSession) -> bool {
    session.source != SessionSource::Routine
        && !(session.is_background() && session.instructions.is_some())
        && session.owner_user().is_ok()
}

/// The code-mode kind of `session`'s current turn: TypeScript where
/// [`permissions_apply`] says no, else what `kinds` resolved for the turn.
pub async fn session_code_mode_kind(
    kinds: &dyn super::CodeModeKinds,
    session: &AgentSession,
) -> CodeModeKind {
    if !permissions_apply(session) {
        return CodeModeKind::TypeScript;
    }
    match session.owner_user() {
        Ok(owner) => kinds.code_mode_kind(session.id, owner).await,
        Err(_) => CodeModeKind::TypeScript,
    }
}

/// [`session_code_mode_kind`] for `turn`, the turn a call claims, looked up
/// without reading the session where its kind is already known
/// ([`CodeModeKinds::claimed_turn_code_mode_kind`](super::CodeModeKinds::claimed_turn_code_mode_kind)).
pub async fn claimed_turn_code_mode_kind(
    kinds: &dyn super::CodeModeKinds,
    session: &AgentSession,
    turn: macro_uuid::Uuid,
) -> CodeModeKind {
    if !permissions_apply(session) {
        return CodeModeKind::TypeScript;
    }
    match session.owner_user() {
        Ok(owner) => {
            kinds
                .claimed_turn_code_mode_kind(session.id, turn, owner)
                .await
        }
        Err(_) => CodeModeKind::TypeScript,
    }
}

/// How the session owner answered a held program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldAnswer {
    /// Approved: run it.
    Allowed {
        /// Once, or for the rest of the session.
        scope: AllowScope,
        /// Who answered, as a Macro user id.
        answered_by: Option<String>,
    },
    /// Not approved; it doesn't run.
    Declined(DeclineReason),
}

/// A held program's answer and the approval it was held as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldOutcome {
    /// The tool approval's id, for traces.
    pub approval_id: Option<String>,
    /// The answer.
    pub answer: HoldAnswer,
}

/// A program waiting for the session owner to allow the methods it may
/// call that the policy sets to ask.
#[derive(Debug, Clone)]
pub struct PermissionHold {
    /// The session whose agent sent it.
    pub session: AgentSessionId,
    /// The only person who may approve or decline it.
    pub owner: MacroUserIdStr<'static>,
    /// The execution it would run as.
    pub execution: ExecutionId,
    /// What it would run, for the card's "what will run".
    pub program: SdkProgram,
    /// The methods asked about. Never empty.
    pub methods: Vec<MethodInfo>,
}

/// Holds a program for the session owner. Real: `agent_egress`'s
/// `ToolApprovalService` under the `macro-sdk` slug.
// `async_trait`: the service holds it as `Arc<dyn PermissionHolds>`.
#[async_trait]
pub trait PermissionHolds: Send + Sync + 'static {
    /// Wait until `hold` is answered, expires or its turn ends. Dropping the
    /// future cancels it.
    async fn hold(&self, hold: PermissionHold) -> Result<HoldOutcome, CodeModeError>;
}

/// The gate's parts, wired where the real crates are; absent, a
/// [`CodeModeKind::Permissions`] turn's `ExecuteCode` refuses
/// ([`PERMISSIONS_UNAVAILABLE`]).
pub struct PermissionGate {
    /// Reads `sdk` programs.
    pub analyzer: Arc<dyn SdkAnalyzer>,
    /// Describes SDK methods.
    pub catalog: Arc<dyn MethodCatalog>,
    /// The agent's and session's policies.
    pub policies: Arc<dyn AgentPolicies>,
    /// Holds programs for the owner.
    pub holds: Arc<dyn PermissionHolds>,
    /// Runs programs the gate let through.
    pub runner: Arc<dyn SdkRunner>,
}

/// The line above an analyzer refusal's diagnostics: the tool call itself
/// worked, the program was refused before anything ran. Without it, a model
/// read a refusal as its own failed tool call ("wrong tool name").
pub const CANNOT_ANALYZE: &str = "The program wasn't run: it isn't written in Macro's SDK language, so its SDK calls couldn't be checked. Fix what's below and send it again.";

/// What a flag-on `ExecuteCode` says on a server without the gate wired.
pub const PERMISSIONS_UNAVAILABLE: &str =
    "agent permissions aren't available on this server yet; nothing ran.";

/// One method a gate decision is about: the catalog's description, its
/// resolved state and where that came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatedMethod {
    /// The method key, e.g. `Task.rename`.
    #[schema(value_type = String)]
    pub method: MethodKey,
    /// Its SDK entity; absent for a method the SDK doesn't know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// The entity's display name; absent for an unknown method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_label: Option<String>,
    /// Its kind; absent for an unknown method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    pub kind: Option<Kind>,
    /// One line on what it does; absent for an unknown method.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Its resolved state.
    #[schema(value_type = String)]
    pub state: PermissionState,
    /// Where the state came from.
    #[schema(value_type = String)]
    pub level: Level,
}

impl GatedMethod {
    fn new(
        method: MethodKey,
        info: Option<&MethodInfo>,
        state: PermissionState,
        level: Level,
    ) -> Self {
        Self {
            method,
            entity: info.map(|info| info.entity.clone()),
            entity_label: info.map(|info| info.entity_label.clone()),
            kind: info.map(|info| info.kind),
            summary: info.map(|info| info.summary.clone()),
            state,
            level,
        }
    }

    /// The method in the agent's words: key and plain words.
    fn described(&self) -> String {
        match &self.summary {
            Some(summary) => format!("{} ({summary})", self.method),
            None => format!("{} (a method the SDK doesn't have)", self.method),
        }
    }
}

/// Why an asked program didn't run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeclineReason {
    /// The owner said no.
    Denied,
    /// Someone cancelled it, or its turn ended first.
    Cancelled,
    /// Nobody answered in time.
    Expired,
}

/// How far an approval reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AllowScope {
    /// This call only.
    Once,
    /// The asked methods for the rest of the session.
    Session,
}

/// What the gate decided about a [`CodeModeKind::Permissions`] execution,
/// on its record and receipt. Absent on TypeScript executions and on
/// permission executions that asked nothing, so flag-off records and
/// receipts serialize exactly as on main.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExecutionPermission {
    /// It may call a method set to deny (or unknown); nothing ran.
    Blocked {
        /// The denied methods.
        methods: Vec<GatedMethod>,
    },
    /// It needed the owner's approval and didn't get it; nothing ran.
    Declined {
        /// Why.
        reason: DeclineReason,
        /// The methods asked about.
        methods: Vec<GatedMethod>,
    },
    /// The owner approved the asked methods and it ran.
    // On the variant, not `rename_all_fields`, which the OpenAPI schema
    // ignores.
    #[serde(rename_all = "camelCase")]
    Allowed {
        /// The methods asked about.
        asked: Vec<GatedMethod>,
        /// Who approved it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answered_by: Option<String>,
        /// Once or for the session.
        scope: AllowScope,
    },
}

/// Where the gate stopped a program, with what its record says.
#[derive(Debug)]
pub(super) struct GateStop {
    /// The record's error, for the agent.
    pub error: String,
    /// The record's permission field.
    pub permission: Option<ExecutionPermission>,
    /// The span's outcome.
    pub outcome: &'static str,
}

/// What the gate let through before anyone was asked: the methods set to
/// ask, empty when everything is allowed.
#[derive(Debug, Default)]
pub(super) struct Admitted {
    /// The methods the owner must approve.
    pub asked: Vec<GatedMethod>,
    /// Every method the program may call.
    pub methods: usize,
}

impl PermissionGate {
    /// Step 1: the methods `program` may call, or the analyzer's
    /// diagnostics as the record's refusal.
    pub(super) async fn analyze(&self, program: &SdkProgram) -> Result<Vec<MethodKey>, GateStop> {
        let analysis = self
            .analyzer
            .analyze(&program.sdk)
            .await
            .map_err(|diagnostics| GateStop {
                error: format!(
                    "{CANNOT_ANALYZE}\n\n{}",
                    diagnostics
                        .into_iter()
                        .map(|diagnostic| diagnostic.rendered)
                        .collect::<Vec<_>>()
                        .join("\n\n")
                ),
                permission: None,
                outcome: "cannot_analyze",
            })?;
        Ok(analysis.methods.into_iter().collect())
    }

    /// Steps 2-3: resolve `methods`, refuse on any deny. `Err(Ok(stop))` is
    /// a refusal for the record; `Err(Err(error))` a failure to check.
    pub(super) async fn resolve(
        &self,
        identity: &ExecutionIdentity,
        methods: Vec<MethodKey>,
    ) -> Result<Admitted, Result<GateStop, CodeModeError>> {
        if methods.is_empty() {
            return Ok(Admitted::default());
        }
        let resolved = self
            .policies
            .resolve(
                &identity.owner,
                identity.agent_id,
                identity.conversation,
                &methods,
            )
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not resolve the agent's permissions");
                Err(CodeModeError::Unavailable)
            })?;
        let mut denied = Vec::new();
        let mut asked = Vec::new();
        for method in &methods {
            let info = self.catalog.describe(method);
            let (state, level) = match (
                &info,
                resolved.iter().find(|resolved| &resolved.method == method),
            ) {
                // The SDK doesn't know it, whatever a policy says.
                (None, _) => (PermissionState::Deny, Level::Unknown),
                (Some(_), Some(resolved)) => (resolved.state, resolved.level),
                // Asked and not answered: fail closed.
                (Some(_), None) => (PermissionState::Deny, Level::Unknown),
            };
            let gated = GatedMethod::new(method.clone(), info.as_ref(), state, level);
            match state {
                PermissionState::Deny => denied.push(gated),
                PermissionState::Ask => asked.push(gated),
                PermissionState::Allow => {}
            }
        }
        if !denied.is_empty() {
            return Err(Ok(GateStop {
                error: blocked_text(&denied),
                permission: Some(ExecutionPermission::Blocked { methods: denied }),
                outcome: "blocked",
            }));
        }
        Ok(Admitted {
            asked,
            methods: methods.len(),
        })
    }

    /// Step 5: hold for the owner. `Ok` with the approval to record when it
    /// may run; `Err` with the refusal when it may not.
    pub(super) async fn hold(
        &self,
        identity: &ExecutionIdentity,
        program: &SdkProgram,
        asked: &[GatedMethod],
        cancel: &CancellationToken,
    ) -> Result<(ExecutionPermission, Option<String>), Result<GateStop, CodeModeError>> {
        let methods: Vec<MethodInfo> = asked
            .iter()
            .filter_map(|method| self.catalog.describe(&method.method))
            .collect();
        let hold = PermissionHold {
            session: identity.session,
            owner: identity.owner.clone(),
            execution: identity.execution,
            program: program.clone(),
            methods,
        };
        let outcome = tokio::select! {
            biased;
            () = cancel.cancelled() => HoldOutcome {
                approval_id: None,
                answer: HoldAnswer::Declined(DeclineReason::Cancelled),
            },
            outcome = self.holds.hold(hold) => outcome.map_err(Err)?,
        };
        let owner = identity.owner.email_str();
        match outcome.answer {
            HoldAnswer::Allowed {
                mut scope,
                answered_by,
            } => {
                if scope == AllowScope::Session {
                    let keys: Vec<MethodKey> =
                        asked.iter().map(|method| method.method.clone()).collect();
                    // The person approved this call either way; without the
                    // session entry the record says once, as the next call
                    // will ask again.
                    if let Err(error) = self
                        .policies
                        .allow_for_session(identity.conversation, &keys)
                        .await
                    {
                        tracing::error!(error = ?error, "could not allow the asked methods for the session");
                        scope = AllowScope::Once;
                    }
                }
                Ok((
                    ExecutionPermission::Allowed {
                        asked: asked.to_vec(),
                        answered_by,
                        scope,
                    },
                    outcome.approval_id,
                ))
            }
            HoldAnswer::Declined(reason) => Err(Ok(GateStop {
                error: declined_text(reason, owner, asked),
                permission: Some(ExecutionPermission::Declined {
                    reason,
                    methods: asked.to_vec(),
                }),
                outcome: "declined",
            })),
        }
    }
}

/// Record what the run's backstop saw against the analyzer's set on the
/// gate's span (`audit_called`, `audit_unapproved`, `audit_unwatched`), and
/// warn naming any call the analyzer didn't report: an analyzer or kind-table
/// gap to fix. Audit only: the run already happened.
pub(super) fn record_audit(span: &tracing::Span, audit: Option<&MethodAudit>) {
    let Some(audit) = audit else {
        return;
    };
    span.record("audit_called", audit.called.len());
    span.record("audit_unapproved", audit.unapproved.len());
    span.record("audit_unwatched", audit.unwatched.len());
    if !audit.unapproved.is_empty() {
        tracing::warn!(
            parent: span,
            unapproved = ?audit.unapproved,
            truncated = audit.truncated,
            "a permissions program called SDK methods the analyzer did not report"
        );
    }
}

/// The record of a program whose turn ended while it waited.
pub(super) fn turn_ended(owner: &str, asked: &[GatedMethod]) -> GateStop {
    GateStop {
        error: declined_text(DeclineReason::Cancelled, owner, asked),
        permission: Some(ExecutionPermission::Declined {
            reason: DeclineReason::Cancelled,
            methods: asked.to_vec(),
        }),
        outcome: "declined",
    }
}

/// The record of a program held in a session that can't ask anyone: no
/// turn is running there, or its client went away.
pub(super) fn unheld(asked: &[GatedMethod]) -> GateStop {
    GateStop {
        error: format!(
            "This program did not run: it needs a person's approval for: {}, and nobody can \
             be asked from here. The person can allow these methods for this agent in Macro \
             (Settings > Agents), or ask again in a Macro chat. Don't try to do the same thing \
             another way.",
            listed(asked)
        ),
        permission: Some(ExecutionPermission::Declined {
            reason: DeclineReason::Cancelled,
            methods: asked.to_vec(),
        }),
        outcome: "declined",
    }
}

fn listed(methods: &[GatedMethod]) -> String {
    methods
        .iter()
        .map(GatedMethod::described)
        .collect::<Vec<_>>()
        .join("; ")
}

/// What a public-MCP agent is told of a program that may call denied
/// methods: it has no permission tools, so the person changes the setting
/// in Macro.
pub(super) fn blocked_text_outside_macro(denied: &[GatedMethod]) -> String {
    format!(
        "This program did not run: this agent is not allowed to use {}. Nothing ran. Do not \
         try to do this another way. The person can change this agent's permissions in Macro \
         (Settings > Agents).",
        listed(denied)
    )
}

/// What the agent is told of a program that may call denied methods.
pub(super) fn blocked_text(denied: &[GatedMethod]) -> String {
    format!(
        "This program did not run: this agent is not allowed to use {}. Nothing ran. Do not \
         try to do this another way. If the person wants to allow it, call ShowPermissions \
         with these methods so they can see the setting, or ChangePermissions to propose a \
         change they can apply.",
        listed(denied)
    )
}

/// What the agent is told of an asked program that wasn't approved.
pub(super) fn declined_text(reason: DeclineReason, owner: &str, asked: &[GatedMethod]) -> String {
    let methods = listed(asked);
    match reason {
        DeclineReason::Denied => format!(
            "{owner} declined this program, so it did not run. It needed approval for: \
             {methods}. Tell the person who asked that {owner} declined it, and do not try to \
             do the same thing another way."
        ),
        DeclineReason::Cancelled => format!(
            "This program was cancelled before {owner} approved it, so it did not run. It \
             needed approval for: {methods}. Tell the person who asked, and do not try to do \
             the same thing another way."
        ),
        DeclineReason::Expired => format!(
            "{owner} did not approve this program in time, so it did not run. It needed \
             approval for: {methods}. Tell the person who asked that it needs {owner} to \
             approve it, and stop."
        ),
    }
}

/// A TypeScript turn's answer to a permissions call.
pub const TYPESCRIPT_ONLY_PROGRAM: &str = "This session runs TypeScript programs: send source, a TypeScript module exporting async function main, as ExecuteCode's description says, not sdk or module. Nothing ran.";

/// A permissions turn's answer to a TypeScript call.
pub const PERMISSIONS_ONLY_PROGRAM: &str = "This session runs SDK programs checked against the agent's permissions: send sdk (and optionally module), as ExecuteCode's description says, not source or revise. Nothing ran.";
