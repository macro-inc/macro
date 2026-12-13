//! This module defines all of the ports that the frecency domain requires

use chrono::{DateTime, Utc};
use entity_kind::Entity;
use macro_user_id::user_id::MacroUserIdStr;

use crate::models::{
    AggregateFrecency, AggregateId, EventAggregationStats, EventRecord, EventRecordWithId,
    FrecencyByIdsRequest, FrecencyPageRequest, FrecencyPageResponse, FrecencyQueryErr,
};

/// Trait for interacting with the storage of [EventRecord] records
pub trait EventRecordStorage: Send + Sync + 'static {
    /// The error type that can occur
    type Err: Send;
    /// write a new [EventRecord] into storage
    fn set_event(&self, record: EventRecord) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// A batch of events one aggregation pass claimed.
pub type ClaimedEvents<Id> = Vec<EventRecordWithId<'static, Id>>;

/// trait for getting the events which have not yet been aggregated
pub trait UnprocessedEventsRepo: Send + Sync + 'static {
    /// the error type that can occur
    type Err: Send;
    /// The type used to identify events
    type EventId: Send;

    /// Claim the events which have not yet been aggregated, taking the
    /// aggregation lock for the pass. `None` when another poller holds that
    /// lock: with several replicas polling, that is the steady state, not a
    /// failure, and this pass has nothing to do or release.
    fn get_unprocessed_events(
        &self,
    ) -> impl Future<Output = Result<Option<ClaimedEvents<Self::EventId>>, Self::Err>> + Send;

    /// mark the input event as processed such that it will not be retrieved as part of the [UnprocessedEventsRepo::get_unprocessed_events]
    fn mark_processed<'a>(
        &self,
        event: Vec<EventRecordWithId<'a, Self::EventId>>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// fetches the records for the input [AggregateId] s
    fn get_aggregates_for_users_entities(
        &self,
        agregates: Vec<AggregateId<'_>>,
    ) -> impl Future<Output = Result<Vec<AggregateFrecency>, Self::Err>> + Send;

    /// writes multiple aggregate records
    fn set_aggregates(
        &self,
        aggregates: Vec<AggregateFrecency>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// trait for interacting with the storage of [AggregateFrecency] records
pub trait AggregateFrecencyStorage: Send + Sync + 'static {
    /// the error type that can occur
    type Err: Send;

    /// retrieve the top frecency score records for this user
    fn get_top_entities(
        &self,
        req: FrecencyPageRequest<'_>,
    ) -> impl Future<Output = Result<Vec<AggregateFrecency>, Self::Err>> + Send;

    /// write an [AggregateFrecency] back to storage
    fn set_aggregate(
        &self,
        frecency: AggregateFrecency,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// retrieve the specific aggregate record for the input entities + user pair
    fn get_aggregate_for_user_entities<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
        entities: &'a [Entity<'a>],
    ) -> impl Future<Output = Result<Vec<AggregateFrecency>, Self::Err>> + Send;
}

/// port for getting the current system time
/// This is useful because the system time is always changing in the real world.
/// Having a trait allows tests to be consistent
pub trait TimeGetter: Send + Sync + 'static {
    /// get the current system time
    fn now(&self) -> DateTime<Utc>;
}

/// trait that defines the api interface for sending events into the frecency aggregation pipeline
pub trait EventIngestorService: Send + Sync + 'static {
    /// send the input event to the frecency aggregation pipeline
    fn track_event(
        &self,
        event: EventRecord,
    ) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
}

/// trait which defines the interface for a push aggregator service.
/// This is used to compute frecency scores in the background.
/// A push service receives single events as they are created
pub trait PushEventAggregatorService: Send + Sync + 'static {
    /// given some input [EventRecord] update the [AggregateFrecency] for said record
    fn append_event_to_aggregate(
        &self,
        event: EventRecord,
    ) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
}

/// trait which defines the interface For a pull aggregator service.
/// This is used to compute frecency scores in the background.
/// A pull service receives batches of events at certain intervals
pub trait PullEventAggregatorService: Send + Sync + 'static {
    /// read the events that need processing, and then write the aggregate values to the db
    fn append_events_to_aggregate(
        &self,
    ) -> impl Future<Output = Result<EventAggregationStats, anyhow::Error>> + Send + '_;
}

/// The service level interface for querying frecency data
#[cfg_attr(feature = "mock", mockall::automock)]
pub trait FrecencyQueryService: Send + Sync + 'static {
    /// get the [FrecencyPageResponse] for the input [FrecencyPageRequest]
    fn get_frecency_page<'a>(
        &self,
        query: FrecencyPageRequest<'a>,
    ) -> impl Future<Output = Result<FrecencyPageResponse, FrecencyQueryErr>> + Send;

    /// the the [FrecencyPageResponse] for the input [FrecencyByIdsRequest]
    fn get_frecencies_by_ids<'a>(
        &self,
        request: FrecencyByIdsRequest<'a>,
    ) -> impl Future<Output = Result<FrecencyPageResponse, FrecencyQueryErr>> + Send;
}
