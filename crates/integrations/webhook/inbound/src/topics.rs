//! The broker topics the webhook system subscribes to.
//!
//! One declaration shared by both consumption paths — the durable ingestion
//! consumer (`inbound::kafka_consumer`) and the process-level SSE consumer
//! (`inbound::kafka_stream_consumer`) — so the two can never drift onto
//! different topic sets.

use agent_mail_events::AgentMailMacroEvent;
use agent_session::domain::events::AgentSessionLifecycleMacroEvent;
use agent_trigger_core::broker_events::AgentSessionMacroEvent;
use call_core::notification_events::CallNotificationMacroEvent;
use channels_core::broker_events::ChannelMacroEvent;
use documents::domain::events::DocumentMacroEvent;
use messages_outbound::broker::MessageMacroEvent;
use password_events::PasswordMacroEvent;
use user_events::UserMacroEvent;
use webhook_core::events::WebhookMacroEvent;

macro_event_broker_core::declare_topics!(
    DeclaredMacroEvent: DocumentMacroEvent,
    ChannelMacroEvent,
    CallNotificationMacroEvent,
    MessageMacroEvent,
    WebhookMacroEvent,
    AgentSessionMacroEvent,
    AgentSessionLifecycleMacroEvent,
    UserMacroEvent,
    PasswordMacroEvent,
    AgentMailMacroEvent,
);
