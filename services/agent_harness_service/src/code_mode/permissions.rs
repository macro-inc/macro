//! Agent permissions' harness adapters: the `enable-agent-permissions` flag
//! that sets each turn's code-mode kind, the gate's parts over the real
//! crates (the SDK kind table, the policy store, the tool approvals the
//! owner answers, and code execution's two-piece runtime), and the analyzer
//! port's fail-closed stand-in until the SDK language analyzer lands. The
//! gate itself is `agent_code_mode::domain::gate`.

use std::sync::Arc;

use agent_code_mode::domain::permission_settings::PermissionSettings;
use agent_code_mode::domain::{
    AGENT_PERMISSIONS_FLAG, AllowScope, Analysis, CodeModeError, DeclineReason, Diagnostic,
    ExecutorSdkRunner, HoldAnswer, HoldOutcome, OwnerRollout, PermissionGate, PermissionHold,
    PermissionHolds, SdkAnalyzer,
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

/// [`AGENT_PERMISSIONS_FLAG`] for a session owner. Off without a flag client
/// (local stacks without PostHog) or when the flags can't be read.
pub struct PermissionsFlag<Flags>(pub Option<Flags>);

#[async_trait]
impl<Flags: feature_flags::FeatureFlags + 'static> OwnerRollout for PermissionsFlag<Flags> {
    async fn enabled(&self, owner: &MacroUserIdStr<'static>) -> bool {
        let Some(flags) = &self.0 else {
            return false;
        };
        flags
            .load(owner)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not read the agent permissions flag");
            })
            .is_ok_and(|snapshot| snapshot.is_enabled(AGENT_PERMISSIONS_FLAG))
    }
}

/// What a flag-on program is told until the SDK language analyzer is
/// installed: nothing it sends can be read, so nothing runs.
pub const ANALYZER_UNAVAILABLE: &str = "agent permissions can't read SDK programs on this server yet: the SDK language analyzer isn't installed. Nothing ran.";

/// The analyzer port until `agent_language` lands: every program is
/// refused, so no unchecked program ever runs.
pub struct AnalyzerUnavailable;

impl SdkAnalyzer for AnalyzerUnavailable {
    fn analyze(&self, _sdk: &str) -> Result<Analysis, Vec<Diagnostic>> {
        Err(vec![Diagnostic {
            rendered: ANALYZER_UNAVAILABLE.to_owned(),
        }])
    }
}

/// The gate's parts and the permission tools' settings, over the real
/// crates.
pub struct PermissionParts {
    /// The gate; absent without a code runner, when a flag-on program is
    /// refused.
    pub gate: Option<Arc<PermissionGate>>,
    /// What `ShowPermissions` and `ChangePermissions` read and change.
    pub settings: PermissionSettings,
}

/// Build the gate over the SDK kind table, the policy store in `pool`, the
/// owner holds `approvals` keeps, and `executor`. The analyzer is
/// [`AnalyzerUnavailable`] until the SDK language analyzer is wired.
pub fn permission_parts<Sessions>(
    pool: sqlx::PgPool,
    sessions: Sessions,
    approvals: Arc<dyn PermissionApprovals>,
    executor: Option<Arc<dyn ProgramExecutor>>,
) -> anyhow::Result<PermissionParts>
where
    Sessions: AgentSessionRepo + Clone + Send + Sync + 'static,
{
    let table = sdk_catalog::embedded()?;
    let catalog: Arc<dyn agent_code_mode::domain::permissions::MethodCatalog> =
        Arc::new(catalog::KindTableCatalog(table));
    let policies: Arc<dyn agent_code_mode::domain::permissions::AgentPolicies> =
        Arc::new(policies::StorePolicies {
            permissions: agent_permissions::domain::service::AgentPermissionsService::new(
                agent_permissions::outbound::pg::PgPolicyStore::new(pool),
                agent_permissions::outbound::sdk_catalog::from_table(table)?,
                policies::SessionAgents,
            ),
            sessions: sessions.clone(),
        });
    let gate = executor.map(|executor| {
        Arc::new(PermissionGate {
            analyzer: Arc::new(AnalyzerUnavailable),
            catalog: Arc::clone(&catalog),
            policies: Arc::clone(&policies),
            holds: Arc::new(EgressPermissionHolds {
                sessions,
                approvals,
            }),
            runner: Arc::new(ExecutorSdkRunner(executor)),
        })
    });
    Ok(PermissionParts {
        gate,
        settings: PermissionSettings::new(policies, catalog),
    })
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
