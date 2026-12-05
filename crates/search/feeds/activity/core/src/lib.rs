#![deny(missing_docs)]
//! The activity protocol and its storage/consumer machinery.
//!
//! One activity: a principal did something to an entity at a time. Every
//! activity surface (feeds, entity timelines, soup attribution sorts) is a
//! query over the single `activity_events` table; there are no derived
//! tables.
//!
//! Ownership boundary: this crate owns **what an activity is** — the
//! durable [`Action`](models::Action) vocabulary, the
//! [`Activity`](models::Activity) row shape, and the
//! [`DomainActivity`](models::DomainActivity) contract. Domain
//! crates own **what counts as activity in their domain**: they depend on
//! this crate with `default-features = false` (models only) and implement
//! their own event → activity mappings. The hosting service is the
//! composition root: it declares the consumed topics and dispatches each
//! decoded event to the owning domain's mapping.
//!
//! Feature markers preserve the family's policy and realtime configuration.
//! Postgres and Kafka transports live in the sibling adapter packages;
//! `consumer` and `realtime` enable core orchestration only. Models and wire
//! events are always available.
//!
//! Domain layer: the activity model, storage and realtime ports, and the
//! realtime distribution service.

#[cfg(feature = "reads")]
pub mod activity_range;
pub mod events;
pub mod models;
pub mod overview;
pub mod ports;
pub mod property_visibility;
#[cfg(feature = "realtime")]
pub mod realtime;
#[cfg(feature = "reads")]
pub mod service;
pub mod timeline;
pub mod visible_reads;

#[cfg(feature = "consumer")]
pub mod announcements;
#[cfg(feature = "consumer")]
pub mod materializer;

pub use crate::events::{ActivityMacroEvent, ActivityTopicEvent, ActivityWireRow, PurgeRecipient};

pub use crate::models::{
    AccessRequest, Action, ActionDecodeError, ActionTag, Activity, ActivityRecord, ActivitySource,
    Actor, AgentApprovalDanger, AgentCredentialNeed, AgentRequest, AgentRequestKind,
    AgentRequestScreenshot, AppearanceChange, AppearanceUpdate, Attribution, CallStart,
    CommonAction, DomainActivity, DroppedPropertyValue, EntityType, Ingest, InitiativeTaskChange,
    MergedRecordName, NON_TOUCH_ACTION_TAGS, ParticipantChange, PropertyChange, PurgedActivity,
    RecordMerge, RecordedAction, TimeLog, TimeLogSource, VIEW_ACTION_TAGS, activity_id, event_time,
};

pub use crate::overview::{
    ActivityOverview, ActivityOverviewError, ActivityWindow, ActivityWindowError, DayCount,
    EntityRank, MAX_ACTIVITY_WINDOW_DAYS, TOP_ENTITY_LIMIT, trailing_year,
};

pub use crate::ports::{ActivityAudienceExpander, ActivityRealtimePublisher};

pub use crate::ports::{
    ActivityFeedPage, ActivityRange, ActivityReads, EntityActivityMap, SeenLog,
    SubjectActivityPresence, UserActivity,
};

#[cfg(feature = "realtime")]
pub use crate::realtime::{
    ActivityRealtimeConsumerService, ActivitySubscription, ActivitySubscriptionExit,
    ActivitySubscriptionService, ActivitySubscriptionUpdate, ActivityTopicEventConsumer,
    NoOpActivitySubscriptionService,
};

#[cfg(feature = "reads")]
pub use crate::{
    ports::{ActivityMetadataResolver, ActivityPropertyMetadata},
    service::{ActivityReadService, NoopActivityMetadataResolver, ResolvedActivityRange},
};
