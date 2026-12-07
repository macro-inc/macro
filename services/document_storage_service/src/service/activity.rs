//! Composition root for the activity consumer.
//!
//! DSS is the one place that legitimately knows every domain, so it declares
//! which topics feed activity and dispatches each decoded event to the
//! owning domain's mapping. All semantics live in the domain crates; all
//! machinery lives in the `activity` crate. This module also composes the
//! shared activity and channel-log writes into one transaction.

use activity_core::Ingest;
use agent_approval_events::AgentApprovalMacroEvent;
use agent_session_core::events::AgentSessionLifecycleMacroEvent;
use ai_chat_core::events::ChatMacroEvent;
use call_core::events::CallMacroEvent;
use channels_core::broker_events::ChannelMacroEvent;
use databases_core::events::DatabaseMacroEvent;
use documents_core::events::DocumentMacroEvent;
use email_core::events::EmailMacroEvent;
use folder_core::events::ProjectMacroEvent;
use forms_core::events::FormMacroEvent;
use macro_event_broker_core::MacroEvent as _;
use messages_core::events::MessageMacroEvent;
use password_events::PasswordMacroEvent;
use project_core::events::InitiativeMacroEvent;
use properties_core::events::PropertyMacroEvent;
use time_tracking_core::events::TimeEntryMacroEvent;

#[allow(clippy::enum_variant_names)]
mod source {
    use super::*;

    macro_event_broker_core::declare_topics!(
        ActivitySourceEvent:
            DocumentMacroEvent,
            ChannelMacroEvent,
            MessageMacroEvent,
            ChatMacroEvent,
            ProjectMacroEvent,
            EmailMacroEvent,
            PropertyMacroEvent,
            CallMacroEvent,
            InitiativeMacroEvent,
            DatabaseMacroEvent,
            FormMacroEvent,
            AgentSessionLifecycleMacroEvent,
            TimeEntryMacroEvent,
            PasswordMacroEvent,
            AgentApprovalMacroEvent,
    );
}
pub(crate) use source::ActivitySourceEvent;

mod persistence;
pub(crate) use persistence::PgChannelActivityRepo;

mod timeline;
pub(crate) use timeline::{ChannelParticipantAudience, ChannelParticipants, TimelinePublisher};

/// Dispatches each event to its owning domain. Document editing sessions use
/// the shared inactivity store; all classification and debounce policy stays
/// in the documents domain.
pub(crate) async fn ingest(
    event: ActivitySourceEvent,
    editing_activity: &impl documents_core::ports::EditingActivityStore,
) -> Ingest {
    fn arm<E: activity_core::ActivitySource>(
        envelope: &macro_event_broker_core::Event<E>,
    ) -> Ingest {
        envelope.event.ingest(envelope.event_id)
    }

    let correlation = event.agent_correlation_id();
    agent_attribution::context::scope(correlation, async {
        match event {
            ActivitySourceEvent::DocumentMacroEvent(e) => {
                let envelope = e.event();
                documents_core::activity::ingest_with_editing_sessions(
                    &envelope.event,
                    envelope.event_id,
                    editing_activity,
                )
                .await
            }
            ActivitySourceEvent::ChannelMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::MessageMacroEvent(e) => {
                let envelope = e.event();
                channels_core::activity::ingest_message_event(envelope.event_id, &envelope.event)
            }
            ActivitySourceEvent::ChatMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::ProjectMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::EmailMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::PropertyMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::CallMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::InitiativeMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::DatabaseMacroEvent(e) => arm(e.event()),
            ActivitySourceEvent::FormMacroEvent(event) => arm(event.event()),
            ActivitySourceEvent::AgentSessionLifecycleMacroEvent(event) => arm(event.event()),
            ActivitySourceEvent::TimeEntryMacroEvent(event) => arm(event.event()),
            ActivitySourceEvent::PasswordMacroEvent(event) => {
                let envelope = event.event();
                channels_core::activity::ingest_password_event(envelope.event_id, &envelope.event)
            }
            ActivitySourceEvent::AgentApprovalMacroEvent(event) => {
                let envelope = event.event();
                channels_core::activity::ingest_agent_approval_event(
                    envelope.event_id,
                    &envelope.event,
                )
            }
        }
    })
    .await
}

pub(crate) use activity_outbound::entity_access_audience::EntityAccessActivityAudience;
