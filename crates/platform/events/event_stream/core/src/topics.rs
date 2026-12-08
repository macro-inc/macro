//! The broker topics carrying public events.
//!
//! One declaration shared by both consumers of public events: webhook
//! ingestion reads [`DeclaredMacroEvent`], each API process' live stream
//! consumer reads the same topics plus the internal ones whose events change
//! access ([`StreamMacroEvent`]), so the two can never drift onto different
//! public topic sets.

#[cfg(test)]
mod test;

use crate::webhook_lifecycle::WebhookMacroEvent;
use activity_core::ActivityMacroEvent;
use agent_approval_events::AgentApprovalMacroEvent;
use agent_mail_events::AgentMailMacroEvent;
use agent_session_core::events::AgentSessionLifecycleMacroEvent;
use agent_trigger_core::broker_events::AgentSessionMacroEvent;
use ai_chat_core::events::ChatMacroEvent;
use bots_core::events::BotMacroEvent;
use calendar_events_core::events::CalendarMacroEvent;
use call_core::events::CallMacroEvent;
use call_core::notification_events::CallNotificationMacroEvent;
use channels_core::broker_events::ChannelMacroEvent;
use channels_core::mention_events::MentionMacroEvent;
use databases_core::events::DatabaseMacroEvent;
use documents_core::events::DocumentMacroEvent;
use email_core::events::EmailMacroEvent;
use folder_core::events::ProjectMacroEvent;
use forms_core::events::FormMacroEvent;
use github_core::broker::GithubWebhookMacroEvent;
use github_pull_requests_core::broker::GithubPullRequestMacroEvent;
use macro_event_topics::{
    MacroAgentSessionLogTopic, MacroChannelTimelineTopic, MacroExampleTopic,
    MacroPasswordVaultTopic, MacroSoupRealtimeTopic, Topic,
};
use messages_core::events::MessageMacroEvent;
use notification_core::models::websocket_notification_event::JsonNotificationMacroEvent;
use password_events::PasswordMacroEvent;
use project_core::events::InitiativeMacroEvent;
use properties_core::events::PropertyMacroEvent;
use teams_core::events::TeamMacroEvent;
use time_tracking_core::events::TimeEntryMacroEvent;
use user_events::UserMacroEvent;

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
    ProjectMacroEvent,
    ChatMacroEvent,
    DatabaseMacroEvent,
    FormMacroEvent,
    InitiativeMacroEvent,
    PropertyMacroEvent,
    CallMacroEvent,
    GithubPullRequestMacroEvent,
    EmailMacroEvent,
    CalendarMacroEvent,
    ActivityMacroEvent,
    JsonNotificationMacroEvent,
    MentionMacroEvent,
    TeamMacroEvent,
    BotMacroEvent,
    GithubWebhookMacroEvent,
    AgentMailMacroEvent,
    TimeEntryMacroEvent,
    AgentApprovalMacroEvent,
);

macro_event_broker_core::declare_topics!(
    StreamMacroEvent: DocumentMacroEvent,
    ChannelMacroEvent,
    CallNotificationMacroEvent,
    MessageMacroEvent,
    WebhookMacroEvent,
    AgentSessionMacroEvent,
    AgentSessionLifecycleMacroEvent,
    UserMacroEvent,
    PasswordMacroEvent,
    ProjectMacroEvent,
    ChatMacroEvent,
    DatabaseMacroEvent,
    FormMacroEvent,
    InitiativeMacroEvent,
    PropertyMacroEvent,
    CallMacroEvent,
    GithubPullRequestMacroEvent,
    EmailMacroEvent,
    CalendarMacroEvent,
    ActivityMacroEvent,
    JsonNotificationMacroEvent,
    MentionMacroEvent,
    TeamMacroEvent,
    BotMacroEvent,
    GithubWebhookMacroEvent,
    AgentMailMacroEvent,
    TimeEntryMacroEvent,
    AgentApprovalMacroEvent,
);

/// The topic events of `M` are published to.
const fn topic_of<M: macro_event_broker_core::MacroEvent>() -> &'static str {
    <<M as macro_event_broker_core::MacroEvent>::EventPayload as macro_event_broker_core::TopicEvent>::Topic::TOPIC_STR
}

/// The [`DeclaredMacroEvent`] topics webhook ingestion reads through a
/// family-specific method (lifecycle, agent triggers, account facts) rather
/// than `ingest_public_event`. Every other declared topic is ingested only as
/// public events matched to webhooks by name, so ingestion can skip a record
/// of one whose events no webhook names before decoding it. A topic that gets
/// its own ingestion method joins this list.
pub const FAMILY_INGESTED_TOPICS: &[&str] = &[
    topic_of::<DocumentMacroEvent>(),
    topic_of::<ChannelMacroEvent>(),
    topic_of::<CallNotificationMacroEvent>(),
    topic_of::<MessageMacroEvent>(),
    topic_of::<WebhookMacroEvent>(),
    topic_of::<AgentSessionMacroEvent>(),
    topic_of::<AgentSessionLifecycleMacroEvent>(),
    topic_of::<UserMacroEvent>(),
];

/// Internal topics the live stream consumer also reads because their events
/// change access: it applies the invalidation and streams nothing.
/// [`StreamMacroEvent`] is [`DeclaredMacroEvent`] plus these. Empty while every
/// access-changing topic (teams, bots, channels, documents) is public, since
/// public topics are read anyway.
pub const ACCESS_CHANGE_TOPICS: &[&str] = &[];

/// Topics neither delivery reads. Each topic in `macro_event_topics` is
/// either subscribed above or listed here, so a new topic fails the coverage
/// test until someone decides. A topic stays here only while no event on it
/// declares [`Access::Public`](macro_event_broker_core::access::Access::Public)
/// (it carries projections, app cache signals or nothing at all); when one
/// does, move the topic to both declarations above and register its names in
/// the catalog.
pub const INTERNAL_TOPICS: &[&str] = &[
    MacroExampleTopic::TOPIC_STR,
    MacroSoupRealtimeTopic::TOPIC_STR,
    // Retired; no event type exists in this repository any more.
    MacroAgentSessionLogTopic::TOPIC_STR,
    // Per-viewer channel timeline fan-out for GraphQL subscriptions
    // (`messages`), projected from committed channel changes.
    MacroChannelTimelineTopic::TOPIC_STR,
    // Id-only hints for the web app's live vault view; every event is
    // internal and none changes an access fact streams cache.
    MacroPasswordVaultTopic::TOPIC_STR,
];
