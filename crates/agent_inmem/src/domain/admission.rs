//! Funding provider-backed turns, independent of the ACP transport.

use agent_api_keys::domain::{SessionFunding, TurnFunding, TurnFundingError};
use agent_session::domain::model::SessionBilling;
use ai_billing::domain::AiAdmissionError;
use ai_usage::AiFeature;
use model_owner::Owner;

#[cfg(test)]
mod test;

/// Fund a new turn of `model` for the trusted session owner, never client
/// metadata: the agent's own key, or Macro usage admitted as `feature`.
/// Non-user owners cannot run this runtime's user-scoped tools or be billed;
/// fail closed rather than substituting a system identity.
/// `feature` is the session's ([`session_feature`]), set by whoever opened it.
pub async fn fund_turn(
    funding: &SessionFunding,
    owner: &Owner,
    agent: Option<macro_uuid::Uuid>,
    feature: AiFeature,
    model: &str,
) -> Result<TurnFunding, TurnFundingError> {
    let user = owner
        .as_user()
        .ok_or(TurnFundingError::Admission(AiAdmissionError::Unavailable))?;
    funding.fund_turn(agent, user, feature, model).await
}

/// The feature a session's turns are admitted and metered as, from how
/// whoever opened it said to meter it.
#[must_use]
pub fn session_feature(billing: SessionBilling) -> AiFeature {
    match billing {
        SessionBilling::Billable => AiFeature::AgentSession,
        SessionBilling::NonBillable => AiFeature::NonBillableAgentSession,
    }
}
