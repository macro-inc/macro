//! Tells other people's clients that an agent teammate's picture changed,
//! through the same `user.picture_changed` event a person's own change
//! publishes, so the contacts fan-out refreshes it live.

use macro_event_broker_core::MacroEventBroker;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use team_agents_core::ports::AgentPictureEvents;
use user_events::{UserMacroEvent, UserPictureChangedMetadata};

use crate::api::context::AuthenticationEventBroker;

/// Publishes agents' picture changes on `macro.users`.
pub struct BrokerAgentPictureEvents(pub AuthenticationEventBroker);

impl AgentPictureEvents for BrokerAgentPictureEvents {
    fn picture_changed(&self, agent: &MacroUserIdStr<'_>, url: Option<&str>) {
        let event = UserMacroEvent::picture_changed(UserPictureChangedMetadata {
            user_id: agent.clone().into_owned(),
            file_id: None,
            url: url.map(str::to_owned),
        });
        if let Err(error) = self.0.send_event(&event) {
            tracing::warn!(
                error = ?error,
                agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()),
                removed = url.is_none(),
                "failed to publish an agent's picture changed event"
            );
        }
    }
}
