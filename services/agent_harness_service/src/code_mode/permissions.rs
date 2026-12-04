//! Agent permissions' harness adapters: the `enable-agent-permissions` flag
//! that sets each turn's code-mode kind, and the owner holds the gate waits
//! on (`agent_egress`'s tool approvals under the `macro-sdk` slug). The
//! gate itself is `agent_code_mode::domain::gate`.
//!
//! Until the real analyzer, catalog and policy crates are wired,
//! [`permission_gate`] returns `None`, so a flag-on turn's `ExecuteCode`
//! refuses with "agent permissions aren't available on this server yet;
//! nothing ran" and no unchecked program ever runs.

use std::sync::Arc;

use agent_code_mode::domain::{
    AGENT_PERMISSIONS_FLAG, AllowScope, CodeModeError, DeclineReason, HoldAnswer, HoldOutcome,
    OwnerRollout, PermissionGate, PermissionHold, PermissionHolds,
};
use agent_egress::domain::approval::{PermissionApprovals, SdkPermissionHold};
use agent_runtime_protocol::domain::tool_approval::ToolApprovalStatus;
use agent_session::domain::ports::AgentSessionRepo;
use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;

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

/// The gate, once its parts exist on this server. None are wired yet: the
/// analyzer (`agent_language`), catalog (`sdk_catalog`), policies
/// (`agent_permissions`) and runner (`code_execution`'s two-piece runtime)
/// are built separately. Wiring them is building a [`PermissionGate`] here
/// with [`EgressPermissionHolds`] as its holds.
pub fn permission_gate() -> Option<Arc<PermissionGate>> {
    None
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
