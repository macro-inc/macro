#![deny(missing_docs)]
//! Facade over the split `activity` crates, kept so imports such as
//! `activity::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `activity_core`: the domain: models, ports and services. No I/O.
//! - `activity_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `activity_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`activity_core`).
pub use activity_core as domain;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`activity_inbound`).
#[cfg(any(feature = "axum", feature = "consumer"))]
pub use activity_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`activity_outbound`).
#[cfg(any(feature = "outbound", feature = "consumer"))]
pub use activity_outbound as outbound;

pub use domain::events::{ActivityMacroEvent, ActivityTopicEvent, ActivityWireRow, PurgeRecipient};

pub use domain::models::{
    AccessRequest, Action, ActionDecodeError, ActionTag, Activity, ActivityRecord, ActivitySource,
    Actor, AppearanceChange, AppearanceUpdate, Attribution, CallStart, CommonAction,
    DomainActivity, EntityType, Ingest, InitiativeTaskChange, NON_TOUCH_ACTION_TAGS,
    ParticipantChange, PropertyChange, PurgedActivity, RecordedAction, VIEW_ACTION_TAGS,
    activity_id, event_time,
};

pub use domain::overview::{
    ActivityOverview, ActivityOverviewError, ActivityWindow, ActivityWindowError, DayCount,
    EntityRank, MAX_ACTIVITY_WINDOW_DAYS, TOP_ENTITY_LIMIT, trailing_year,
};

pub use domain::ports::{ActivityAudienceExpander, ActivityRealtimePublisher};

pub use domain::ports::{
    ActivityFeedPage, ActivityRange, ActivityReads, EntityActivityMap, SeenLog,
    SubjectActivityPresence, UserActivity,
};

#[cfg(feature = "realtime")]
pub use domain::realtime::{
    ActivityRealtimeConsumerService, ActivitySubscription, ActivitySubscriptionExit,
    ActivitySubscriptionService, ActivitySubscriptionUpdate, ActivityTopicEventConsumer,
    NoOpActivitySubscriptionService,
};

#[cfg(feature = "reads")]
pub use domain::{
    ports::{ActivityMetadataResolver, ActivityPropertyMetadata},
    service::{ActivityReadService, NoopActivityMetadataResolver, ResolvedActivityRange},
};

#[cfg(all(feature = "consumer", feature = "realtime"))]
pub use outbound::activity_topic_consumer::ActivityTopicConsumer;

#[cfg(feature = "consumer")]
pub use outbound::kafka_activity_realtime::KafkaActivityRealtimePublisher;
