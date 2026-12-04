//! Request capabilities supplied by the application composition root.

use std::{collections::HashMap, future::Future, pin::Pin, sync::Arc};

use chrono::{DateTime, Utc};
use futures::{StreamExt, stream};
use macro_user_id::user_id::MacroUserIdStr;
use time_tracking_core::planned::DayRange;
use time_tracking_core::planned::LogPlannedSession;
use time_tracking_core::planned::LoggedEntries;
use time_tracking_core::planned::NewPlannedSession;
use time_tracking_core::planned::PlannedSession;
use time_tracking_core::planned::PlannedSessionPage;
use time_tracking_core::planned::PlannedSessionPageRequest;
use time_tracking_core::planned::PlannedSessions;
use time_tracking_core::planned::SessionRange;
use time_tracking_core::service::planned::PlannedSessionService;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::ViewAccessLevel,
    entity_access_core::ports::EntityAccessService,
};
use {
    time_tracking_core::models::LoggedTime, time_tracking_core::models::NewTimeEntry,
    time_tracking_core::models::StartTimer, time_tracking_core::models::StartedTimer,
    time_tracking_core::models::StopTimer, time_tracking_core::models::StoppedTimer,
    time_tracking_core::models::TaskTimeTotal, time_tracking_core::models::TimeEntryChanges,
    time_tracking_core::models::TimeEntryPage, time_tracking_core::models::TimeEntryPageRequest,
    time_tracking_core::models::TimeTrackingError, time_tracking_core::models::TimerState,
    time_tracking_core::service::TimeTrackingService,
};

/// Why a time tracking request failed: the task's access check, or the domain.
#[derive(Debug)]
pub(crate) enum TimeTrackingFailure {
    Access(AccessError),
    Domain(TimeTrackingError),
}

impl From<AccessError> for TimeTrackingFailure {
    fn from(error: AccessError) -> Self {
        Self::Access(error)
    }
}

impl From<TimeTrackingError> for TimeTrackingFailure {
    fn from(error: TimeTrackingError) -> Self {
        Self::Domain(error)
    }
}

/// Object-safe forwarding future for the request's concrete domain service.
pub(crate) type ApiFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, TimeTrackingFailure>> + Send + 'a>>;

/// Bound concurrent page reads; the domain reads one task's entries at a time.
const MAX_CONCURRENT_READS: usize = 16;

/// One page of one task's entries.
pub(crate) type EntryPageRequest = (String, TimeEntryPageRequest);

/// Transport-facing service bundle; implementations mint receipts and delegate policy.
pub(crate) trait TimeTrackingApi: Send + Sync {
    /// Pages of several tasks' entries, in request order, after one access
    /// check for every task; a task the viewer cannot see answers not found.
    fn entry_pages(
        &self,
        user: MacroUserIdStr<'static>,
        requests: Vec<EntryPageRequest>,
    ) -> ApiFuture<'_, Vec<Result<TimeEntryPage, TimeTrackingFailure>>>;
    fn log(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        entry: NewTimeEntry,
    ) -> ApiFuture<'_, LoggedTime>;
    fn update(
        &self,
        user: MacroUserIdStr<'static>,
        entry_id: Uuid,
        changes: TimeEntryChanges,
    ) -> ApiFuture<'_, LoggedTime>;
    fn delete(&self, user: MacroUserIdStr<'static>, entry_id: Uuid)
    -> ApiFuture<'_, TaskTimeTotal>;
    fn timer(&self, user: MacroUserIdStr<'static>) -> ApiFuture<'_, TimerState>;
    fn start(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        start: StartTimer,
    ) -> ApiFuture<'_, StartedTimer>;
    fn stop(&self, user: MacroUserIdStr<'static>, stop: StopTimer) -> ApiFuture<'_, StoppedTimer>;
    fn discard(&self, user: MacroUserIdStr<'static>, timer_id: Uuid) -> ApiFuture<'_, ()>;
    /// The viewer's sessions on a task they can see.
    fn task_sessions(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        page: PlannedSessionPageRequest,
    ) -> ApiFuture<'_, PlannedSessionPage>;
    fn sessions_between(
        &self,
        user: MacroUserIdStr<'static>,
        range: SessionRange,
    ) -> ApiFuture<'_, PlannedSessions>;
    fn logged_between(
        &self,
        user: MacroUserIdStr<'static>,
        days: DayRange,
    ) -> ApiFuture<'_, LoggedEntries>;
    fn plan(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        session: NewPlannedSession,
    ) -> ApiFuture<'_, PlannedSession>;
    fn move_session(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> ApiFuture<'_, PlannedSession>;
    fn remove_session(&self, user: MacroUserIdStr<'static>, session_id: Uuid) -> ApiFuture<'_, ()>;
    fn log_session(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        log: LogPlannedSession,
    ) -> ApiFuture<'_, LoggedTime>;
}

/// Request-scoped time tracking capability, shared by viewer reads and mutations.
///
/// Type erasure keeps domain implementation parameters out of the schema's public type.
#[derive(Clone)]
pub struct TimeTrackingGraphqlContext(pub(crate) Arc<dyn TimeTrackingApi>);

/// Typed capability-minting boundary for the task a request names.
pub trait TimeTrackingAuthorizer: Send + Sync + 'static {
    /// Verify the authenticated viewer's required capability on a task document.
    fn authorize<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send;

    /// View receipts for the task documents the viewer can see, keyed by id;
    /// the rest are left out. One check per task unless overridden.
    fn authorize_views(
        &self,
        user: &MacroUserIdStr<'static>,
        task_ids: &[String],
    ) -> impl Future<
        Output = Result<HashMap<String, EntityAccessReceipt<ViewAccessLevel>>, AccessError>,
    > + Send {
        async move {
            let mut receipts = HashMap::with_capacity(task_ids.len());
            for task_id in task_ids {
                match self.authorize::<ViewAccessLevel>(user, task_id).await {
                    Ok(receipt) => {
                        receipts.insert(task_id.clone(), receipt);
                    }
                    Err(
                        AccessError::Unauthorized
                        | AccessError::UnauthorizedWithMessage(_)
                        | AccessError::NotFound(_)
                        | AccessError::BadRequest(_),
                    ) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(receipts)
        }
    }
}

impl<A: EntityAccessService> TimeTrackingAuthorizer for A {
    async fn authorize<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.generate_entity_access_receipt::<T>(user, None, task_id, EntityType::Document)
            .await
    }

    async fn authorize_views(
        &self,
        user: &MacroUserIdStr<'static>,
        task_ids: &[String],
    ) -> Result<HashMap<String, EntityAccessReceipt<ViewAccessLevel>>, AccessError> {
        self.generate_document_view_access_receipts(user, task_ids)
            .await
    }
}

impl TimeTrackingGraphqlContext {
    /// Compose the time tracking use cases and the receipt-minting boundary.
    pub fn new<S: TimeTrackingService + PlannedSessionService, A: TimeTrackingAuthorizer>(
        service: Arc<S>,
        access: Arc<A>,
    ) -> Self {
        Self(Arc::new(TimeTrackingApiAdapter { service, access }))
    }
}

/// Thin inbound bridge from GraphQL identity to domain capabilities.
struct TimeTrackingApiAdapter<S, A> {
    service: Arc<S>,
    access: Arc<A>,
}

impl<S: TimeTrackingService + PlannedSessionService, A: TimeTrackingAuthorizer> TimeTrackingApi
    for TimeTrackingApiAdapter<S, A>
{
    fn entry_pages(
        &self,
        user: MacroUserIdStr<'static>,
        requests: Vec<EntryPageRequest>,
    ) -> ApiFuture<'_, Vec<Result<TimeEntryPage, TimeTrackingFailure>>> {
        Box::pin(async move {
            let mut task_ids: Vec<String> = requests
                .iter()
                .map(|(task_id, _)| task_id.clone())
                .collect();
            task_ids.sort_unstable();
            task_ids.dedup();
            let receipts = self.access.authorize_views(&user, &task_ids).await?;
            let receipts = &receipts;
            Ok(stream_core::iter(requests)
                .map(|(task_id, page)| async move {
                    let receipt = receipts.get(&task_id).ok_or(TimeTrackingFailure::Domain(
                        TimeTrackingError::NotFound("task"),
                    ))?;
                    Ok(self.service.list_entries(receipt, page).await?)
                })
                .buffered(MAX_CONCURRENT_READS)
                .collect()
                .await)
        })
    }

    fn log(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        entry: NewTimeEntry,
    ) -> ApiFuture<'_, LoggedTime> {
        Box::pin(async move {
            let receipt = self
                .access
                .authorize::<EditAccessLevel>(&user, &task_id)
                .await?;
            Ok(self.service.log_entry(&receipt, entry).await?)
        })
    }

    fn update(
        &self,
        user: MacroUserIdStr<'static>,
        entry_id: Uuid,
        changes: TimeEntryChanges,
    ) -> ApiFuture<'_, LoggedTime> {
        Box::pin(async move { Ok(self.service.update_entry(&user, entry_id, changes).await?) })
    }

    fn delete(
        &self,
        user: MacroUserIdStr<'static>,
        entry_id: Uuid,
    ) -> ApiFuture<'_, TaskTimeTotal> {
        Box::pin(async move { Ok(self.service.delete_entry(&user, entry_id).await?) })
    }

    fn timer(&self, user: MacroUserIdStr<'static>) -> ApiFuture<'_, TimerState> {
        Box::pin(async move { Ok(self.service.timer(&user).await?) })
    }

    fn start(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        start: StartTimer,
    ) -> ApiFuture<'_, StartedTimer> {
        Box::pin(async move {
            let receipt = self
                .access
                .authorize::<EditAccessLevel>(&user, &task_id)
                .await?;
            Ok(self.service.start_timer(&receipt, start).await?)
        })
    }

    fn stop(&self, user: MacroUserIdStr<'static>, stop: StopTimer) -> ApiFuture<'_, StoppedTimer> {
        Box::pin(async move { Ok(self.service.stop_timer(&user, stop).await?) })
    }

    fn discard(&self, user: MacroUserIdStr<'static>, timer_id: Uuid) -> ApiFuture<'_, ()> {
        Box::pin(async move { Ok(self.service.discard_timer(&user, timer_id).await?) })
    }

    fn task_sessions(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        page: PlannedSessionPageRequest,
    ) -> ApiFuture<'_, PlannedSessionPage> {
        Box::pin(async move {
            let receipt = self
                .access
                .authorize::<ViewAccessLevel>(&user, &task_id)
                .await?;
            Ok(self.service.task_sessions(&receipt, page).await?)
        })
    }

    fn sessions_between(
        &self,
        user: MacroUserIdStr<'static>,
        range: SessionRange,
    ) -> ApiFuture<'_, PlannedSessions> {
        Box::pin(async move { Ok(self.service.sessions_between(&user, range).await?) })
    }

    fn logged_between(
        &self,
        user: MacroUserIdStr<'static>,
        days: DayRange,
    ) -> ApiFuture<'_, LoggedEntries> {
        Box::pin(async move { Ok(self.service.logged_between(&user, days).await?) })
    }

    fn plan(
        &self,
        user: MacroUserIdStr<'static>,
        task_id: String,
        session: NewPlannedSession,
    ) -> ApiFuture<'_, PlannedSession> {
        Box::pin(async move {
            let receipt = self
                .access
                .authorize::<EditAccessLevel>(&user, &task_id)
                .await?;
            Ok(self.service.plan_session(&receipt, session).await?)
        })
    }

    fn move_session(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> ApiFuture<'_, PlannedSession> {
        Box::pin(async move {
            Ok(self
                .service
                .move_session(&user, session_id, starts_at, ends_at)
                .await?)
        })
    }

    fn remove_session(&self, user: MacroUserIdStr<'static>, session_id: Uuid) -> ApiFuture<'_, ()> {
        Box::pin(async move { Ok(self.service.remove_session(&user, session_id).await?) })
    }

    fn log_session(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        log: LogPlannedSession,
    ) -> ApiFuture<'_, LoggedTime> {
        Box::pin(async move { Ok(self.service.log_session(&user, session_id, log).await?) })
    }
}
