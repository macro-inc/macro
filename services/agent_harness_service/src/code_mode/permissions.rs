//! Agent permissions' harness adapters: the `enable-agent-permissions` flag
//! that sets each turn's code-mode kind, the gate's parts over the real
//! crates (the SDK kind table, the policy store, the tool approvals the
//! owner answers, code execution's two-piece runtime) and the SDK language
//! analyzer (`agent_language`). The gate itself is
//! `agent_code_mode::domain::gate`.

use std::sync::Arc;

use agent_code_mode::domain::permission_settings::PermissionSettings;
use agent_code_mode::domain::{
    AGENT_PERMISSIONS_FLAG, AllowScope, Analysis, CodeModeError, CodeModeKind, CodeModeKinds,
    DeclineReason, Diagnostic, ExecutorSdkRunner, HoldAnswer, HoldOutcome, ManagedSessions,
    OwnerRollout, PermissionGate, PermissionHold, PermissionHolds, SdkAnalyzer,
};
use agent_egress::domain::approval::{PermissionApprovals, SdkPermissionHold};
use agent_runtime_protocol::domain::tool_approval::ToolApprovalStatus;
use agent_session::domain::ports::AgentSessionRepo;
use async_trait::async_trait;
use code_execution::domain::ProgramExecutor;
use macro_user_id::user_id::MacroUserIdStr;

pub mod catalog;
pub mod policies;

#[cfg(test)]
mod test;

/// Owners whose last-read flag value is kept at once; past it the map is
/// cleared (a failed read then falls back to off again for those owners).
const LAST_KNOWN_OWNERS: usize = 10_000;

/// [`AGENT_PERMISSIONS_FLAG`] for a session owner. Off without a flag client
/// (local stacks without PostHog). When a read fails, the owner's last-read
/// value stands, so a PostHog outage doesn't drop a gated owner back to
/// ungated TypeScript; an owner never read falls back to off, with a warning.
pub struct PermissionsFlag<Flags> {
    flags: Option<Flags>,
    last_known: std::sync::Mutex<std::collections::HashMap<String, bool>>,
}

impl<Flags> PermissionsFlag<Flags> {
    /// Read the flag from `flags`; with none, it is off for everyone.
    pub fn new(flags: Option<Flags>) -> Self {
        Self {
            flags,
            last_known: std::sync::Mutex::default(),
        }
    }

    fn remember(&self, owner: &MacroUserIdStr<'static>, enabled: bool) {
        if let Ok(mut last_known) = self.last_known.lock() {
            if last_known.len() >= LAST_KNOWN_OWNERS && !last_known.contains_key(owner.as_ref()) {
                last_known.clear();
            }
            last_known.insert(owner.as_ref().to_owned(), enabled);
        }
    }

    fn last_known(&self, owner: &MacroUserIdStr<'static>) -> Option<bool> {
        self.last_known
            .lock()
            .ok()
            .and_then(|last_known| last_known.get(owner.as_ref()).copied())
    }
}

#[async_trait]
impl<Flags: feature_flags::FeatureFlags + 'static> OwnerRollout for PermissionsFlag<Flags> {
    async fn enabled(&self, owner: &MacroUserIdStr<'static>) -> bool {
        let Some(flags) = &self.flags else {
            return false;
        };
        match flags.load(owner).await {
            Ok(snapshot) => {
                let enabled = snapshot.is_enabled(AGENT_PERMISSIONS_FLAG);
                self.remember(owner, enabled);
                enabled
            }
            Err(error) => match self.last_known(owner) {
                Some(enabled) => {
                    tracing::warn!(error = ?error, enabled, "could not read the agent permissions flag; using its last value");
                    enabled
                }
                None => {
                    tracing::warn!(error = ?error, "could not read the agent permissions flag and it was never read for this owner; off");
                    false
                }
            },
        }
    }
}

/// What the agent hears when its program couldn't be analyzed at all (the
/// kind table didn't load, or no thread could run the analyzer): nothing
/// ran, so it fails closed.
pub const ANALYZER_UNAVAILABLE: &str = "This program couldn't be checked against the agent's permissions right now, so nothing ran. Try again shortly.";

/// The analyzer's stack: a program nests at most `agent_language::MAX_DEPTH`
/// deep, and the recursive descent needs room for that whatever thread the
/// caller is on.
const ANALYZER_STACK_BYTES: usize = 8 * 1024 * 1024;

/// Analyses running at once in this process, across every gate (session and
/// public MCP): each takes a thread with an 8 MiB stack, so a burst of
/// programs waits its turn instead of spawning one thread each.
const MAX_ANALYSES: usize = 4;

/// The permits for [`MAX_ANALYSES`], shared by every [`LanguageAnalyzer`].
static ANALYSES: std::sync::LazyLock<Arc<tokio::sync::Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(MAX_ANALYSES)));

/// The SDK language analyzer (`agent_language::analyze`) over the SDK kind
/// table this build bundles. Fails closed when the table can't load.
pub struct LanguageAnalyzer {
    table: Option<&'static sdk_catalog::KindTable>,
}

impl LanguageAnalyzer {
    /// Over `sdk_catalog::embedded()`; a table that doesn't load refuses
    /// every program.
    pub fn embedded() -> Self {
        let table = sdk_catalog::embedded()
            .inspect_err(|error| {
                tracing::error!(error = ?error, "the SDK kind table didn't load; permissions programs are refused");
            })
            .ok();
        Self { table }
    }
}

fn unavailable() -> Vec<Diagnostic> {
    vec![Diagnostic {
        rendered: ANALYZER_UNAVAILABLE.to_owned(),
    }]
}

#[async_trait]
impl SdkAnalyzer for LanguageAnalyzer {
    async fn analyze(&self, sdk: &str) -> Result<Analysis, Vec<Diagnostic>> {
        let Some(table) = self.table else {
            return Err(unavailable());
        };
        // On a thread of its own with a known stack, so a deeply nested
        // program gets the analyzer's depth diagnostic, never a stack
        // overflow on a runtime worker's smaller stack; awaited, so no
        // runtime worker waits on it.
        // Held by the thread, so a caller that goes away doesn't free the
        // slot of an analysis still running.
        let Ok(permit) = Arc::clone(&ANALYSES).acquire_owned().await else {
            return Err(unavailable());
        };
        let (sent, analyzed) = tokio::sync::oneshot::channel();
        let source = sdk.to_owned();
        let started = std::thread::Builder::new()
            .name("agent-language".into())
            .stack_size(ANALYZER_STACK_BYTES)
            .spawn(move || {
                let _permit = permit;
                let analyzed = agent_language::analyze(&source, table).map_err(|diagnostics| {
                    diagnostics
                        .iter()
                        .map(|diagnostic| Diagnostic {
                            rendered: diagnostic.render(&source),
                        })
                        .collect::<Vec<_>>()
                });
                // The caller may have gone (its turn stopped); nothing to do.
                let _ = sent.send(analyzed);
            });
        if let Err(error) = started {
            tracing::error!(error = ?error, "could not start the SDK language analyzer");
            return Err(unavailable());
        }
        match analyzed.await {
            Ok(Ok(analysis)) => Ok(Analysis {
                methods: analysis
                    .methods
                    .into_iter()
                    .map(agent_code_mode::domain::permissions::MethodKey)
                    .collect(),
                module_functions: analysis.module_functions,
            }),
            Ok(Err(diagnostics)) => Err(diagnostics),
            Err(_) => {
                tracing::error!("the SDK language analyzer stopped unexpectedly");
                Err(unavailable())
            }
        }
    }
}

/// The gate's parts and the permission tools' settings, over the real
/// crates.
pub struct PermissionParts {
    catalog: Arc<dyn agent_code_mode::domain::permissions::MethodCatalog>,
    policies: Arc<dyn agent_code_mode::domain::permissions::AgentPolicies>,
    holds: Arc<dyn PermissionHolds>,
}

impl PermissionParts {
    /// The gate, analyzing programs with the SDK language analyzer and
    /// running checked ones on `executor`.
    pub fn gate(&self, executor: Arc<dyn ProgramExecutor>) -> Arc<PermissionGate> {
        Arc::new(PermissionGate {
            analyzer: Arc::new(LanguageAnalyzer::embedded()),
            catalog: Arc::clone(&self.catalog),
            policies: Arc::clone(&self.policies),
            holds: Arc::clone(&self.holds),
            runner: Arc::new(ExecutorSdkRunner(executor)),
        })
    }

    /// What `ShowPermissions` and `ChangePermissions` read and change.
    pub fn settings(&self) -> PermissionSettings {
        PermissionSettings::new(Arc::clone(&self.policies), Arc::clone(&self.catalog))
    }
}

/// The gate's parts over the SDK kind table, the policy store in `pool` and
/// the owner holds `approvals` keeps.
pub fn permission_parts<Sessions>(
    pool: sqlx::PgPool,
    sessions: Sessions,
    approvals: Arc<dyn PermissionApprovals>,
) -> anyhow::Result<PermissionParts>
where
    Sessions: AgentSessionRepo + Clone + Send + Sync + 'static,
{
    let table = sdk_catalog::embedded()?;
    Ok(PermissionParts {
        catalog: Arc::new(catalog::KindTableCatalog(table)),
        policies: Arc::new(policies::StorePolicies {
            permissions: agent_permissions::domain::service::AgentPermissionsService::new(
                agent_permissions::outbound::pg::PgPolicyStore::new(pool),
                agent_permissions::outbound::sdk_catalog::from_table(table)?,
                policies::SessionAgents,
            ),
            sessions: sessions.clone(),
        }),
        holds: Arc::new(EgressPermissionHolds {
            sessions,
            approvals,
        }),
    })
}

/// Each turn's code-mode kind, bound once the session code mode that keeps
/// them exists; before that (only during startup), TypeScript.
#[derive(Default)]
pub struct LateCodeModeKinds(std::sync::OnceLock<Arc<dyn CodeModeKinds>>);

impl LateCodeModeKinds {
    /// Read kinds from `kinds` from now on.
    pub fn bind(&self, kinds: Arc<dyn CodeModeKinds>) {
        if self.0.set(kinds).is_err() {
            tracing::warn!("code-mode kinds were already bound");
        }
    }
}

#[async_trait]
impl CodeModeKinds for LateCodeModeKinds {
    async fn code_mode_kind(
        &self,
        session: agent_session::domain::model::AgentSessionId,
        owner: &MacroUserIdStr<'static>,
    ) -> CodeModeKind {
        match self.0.get() {
            Some(kinds) => kinds.code_mode_kind(session, owner).await,
            None => CodeModeKind::TypeScript,
        }
    }
}

/// The managed sessions public-MCP runs are attributed to, from the
/// session store.
pub struct StoredSessions<Sessions>(pub Sessions);

#[async_trait]
impl<Sessions> ManagedSessions for StoredSessions<Sessions>
where
    Sessions: AgentSessionRepo + Send + Sync + 'static,
{
    async fn session(
        &self,
        id: agent_session::domain::model::AgentSessionId,
    ) -> Result<Option<agent_session::domain::model::AgentSession>, CodeModeError> {
        match self.0.get(id).await {
            Ok(session) => Ok(Some(session)),
            Err(agent_session::domain::error::AgentSessionError::NotFound(_)) => Ok(None),
            Err(error) => {
                tracing::error!(error = ?error, "could not read a managed session");
                Err(CodeModeError::Unavailable)
            }
        }
    }
}

/// Holds a program for its session owner through the tool approvals every
/// held call uses, under the `macro-sdk` slug; the approval card answers it.
pub struct EgressPermissionHolds<Sessions> {
    /// Who prompted the session's running turn.
    pub sessions: Sessions,
    /// The tool approvals.
    pub approvals: Arc<dyn PermissionApprovals>,
}

#[async_trait]
impl<Sessions> PermissionHolds for EgressPermissionHolds<Sessions>
where
    Sessions: AgentSessionRepo + Send + Sync + 'static,
{
    async fn hold(&self, hold: PermissionHold) -> Result<HoldOutcome, CodeModeError> {
        let prompter = self
            .sessions
            .turn_prompter(hold.session)
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not read the turn's prompter");
                CodeModeError::Unavailable
            })?;
        let Some(prompter) = prompter else {
            // No turn to ask in: nobody can answer.
            return Ok(HoldOutcome {
                approval_id: None,
                answer: HoldAnswer::Declined(DeclineReason::Cancelled),
            });
        };
        let mut arguments = serde_json::json!({
            "executionId": hold.execution,
            "sdk": hold.program.sdk,
            "methods": hold.methods,
        });
        if let Some(module) = &hold.program.module {
            arguments["module"] = serde_json::json!(module);
        }
        let answered = self
            .approvals
            .hold_permissions(SdkPermissionHold {
                session: hold.session,
                approver: hold.owner.clone(),
                prompter: prompter.clone(),
                methods: hold
                    .methods
                    .iter()
                    .map(|method| method.method.to_string())
                    .collect(),
                arguments,
            })
            .await
            .map_err(|error| {
                tracing::error!(error = ?error, "could not hold a program for approval");
                CodeModeError::Unavailable
            })?;
        let approval_id = Some(answered.id.to_string());
        let answer = match answered.status {
            ToolApprovalStatus::Approved => HoldAnswer::Allowed {
                scope: if answered.remembered {
                    AllowScope::Session
                } else {
                    AllowScope::Once
                },
                answered_by: answered.resolved_by.map(|user| user.as_ref().to_owned()),
            },
            ToolApprovalStatus::Denied => HoldAnswer::Declined(DeclineReason::Denied),
            ToolApprovalStatus::Cancelled => HoldAnswer::Declined(DeclineReason::Cancelled),
            ToolApprovalStatus::Expired | ToolApprovalStatus::Pending => {
                HoldAnswer::Declined(DeclineReason::Expired)
            }
        };
        Ok(HoldOutcome {
            approval_id,
            answer,
        })
    }
}
