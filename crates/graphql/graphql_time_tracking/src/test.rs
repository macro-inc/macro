//! Schema-level tests of the time tracking adapter over a scripted domain.

use std::sync::{Arc, Mutex};

use async_graphql::{
    Context, EmptySubscription, Object, Request, Schema, SimpleObject, Value, value,
};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use graphql_soup::SoupEntityEdges;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use time_tracking_core::planned::DayRange;
use time_tracking_core::planned::LogPlannedSession;
use time_tracking_core::planned::LoggedEntries;
use time_tracking_core::planned::NewPlannedSession;
use time_tracking_core::planned::PlannedSession;
use time_tracking_core::planned::PlannedSessionCursor;
use time_tracking_core::planned::PlannedSessionPage;
use time_tracking_core::planned::PlannedSessionPageRequest;
use time_tracking_core::planned::PlannedSessions;
use time_tracking_core::planned::SessionRange;
use time_tracking_core::service::planned::PlannedSessionService;
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::Entity, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::models::ViewAccessLevel,
};
use {
    time_tracking_core::models::LoggedTime, time_tracking_core::models::NewTimeEntry,
    time_tracking_core::models::RunningTimer, time_tracking_core::models::StartTimer,
    time_tracking_core::models::StartedTimer, time_tracking_core::models::StopTimer,
    time_tracking_core::models::StoppedTimer, time_tracking_core::models::TaskTimeTotal,
    time_tracking_core::models::TimeEntry, time_tracking_core::models::TimeEntryChanges,
    time_tracking_core::models::TimeEntryCursor, time_tracking_core::models::TimeEntryPage,
    time_tracking_core::models::TimeEntryPageRequest, time_tracking_core::models::TimeEntrySource,
    time_tracking_core::models::TimeTrackingError, time_tracking_core::models::TimerState,
    time_tracking_core::service::TaskEditReceipt, time_tracking_core::service::TaskViewReceipt,
    time_tracking_core::service::TimeTrackingService,
};

use {
    time_tracking_core::report::TimeBreakdown, time_tracking_core::report::TimeExport,
    time_tracking_core::report::TimeGroup, time_tracking_core::report::TimeGroupKey,
    time_tracking_core::report::TimeGrouping, time_tracking_core::report::TimePeriod,
    time_tracking_core::report::TimeScope, time_tracking_core::report::TimeSummary,
    time_tracking_core::report::TimeTotal, time_tracking_core::report_service::TimeReportService,
};

use crate::{
    GraphqlPlannedSessionList, GraphqlPlannedSessionPage, LoggedTimeInput, PlannedSessionsInput,
    resolve_planned_sessions, resolve_task_planned_sessions,
};
use crate::{
    GraphqlTimeEntryPage, GraphqlTimeSummary, GraphqlTimeTracking, TimeReportAuthorizer,
    TimeReportGraphqlContext, TimeSummaryInput, TimeTrackingAuthorizer, TimeTrackingGraphqlContext,
    TimeTrackingMutationRoot, load_time_entries, resolve_time_summary, resolve_time_tracking,
    time_entries_loader,
};

const AUTHOR: &str = "macro|author@example.com";
const VIEWER: &str = "macro|viewer@example.com";
const TASK: &str = "00000000-0000-0000-0000-0000000000a1";
const HIDDEN_TASK: &str = "00000000-0000-0000-0000-0000000000a2";
const ENTRY: &str = "0196a000-0000-7000-8000-000000000001";
const OTHER_ENTRY: &str = "0196a000-0000-7000-8000-000000000002";
const TIMER: &str = "0196a000-0000-7000-8000-0000000000f1";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0).unwrap()
}

fn entry(id: &str, author: &str, minutes: u16) -> TimeEntry {
    TimeEntry {
        id: id.parse().unwrap(),
        task_id: TASK.to_string(),
        user_id: user(author),
        date: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
        minutes,
        note: None,
        started_at: None,
        ended_at: None,
        source: TimeEntrySource::Manual,
        created_at: noon(),
        updated_at: noon(),
    }
}

fn timer() -> RunningTimer {
    RunningTimer {
        id: TIMER.parse().unwrap(),
        task_id: TASK.to_string(),
        started_at: noon() - chrono::TimeDelta::hours(9),
        planned_session_id: None,
    }
}

/// A domain refusal the script answers with; built per call, as errors do not clone.
type Refusal = fn() -> TimeTrackingError;

/// What the scripted domain answers.
#[derive(Default)]
struct Script {
    entries: Vec<TimeEntry>,
    timer: Option<RunningTimer>,
    /// The page request the last list received.
    listed: Option<TimeEntryPageRequest>,
    delete: Option<Refusal>,
    start_over_limit: bool,
    /// The start the last `startTimer` received.
    started: Option<StartTimer>,
    sessions: Vec<PlannedSession>,
    /// The session page request the last list received.
    listed_sessions: Option<PlannedSessionPageRequest>,
    /// The span the last calendar read asked for.
    range: Option<SessionRange>,
    remove: Option<Refusal>,
    log: Option<Refusal>,
}

const SESSION: &str = "0196a000-0000-7000-8000-0000000000c1";
const OTHER_SESSION: &str = "0196a000-0000-7000-8000-0000000000c2";

fn session(id: &str) -> PlannedSession {
    PlannedSession {
        id: id.parse().unwrap(),
        task_id: TASK.to_string(),
        user_id: user(AUTHOR),
        starts_at: noon(),
        ends_at: noon() + chrono::TimeDelta::minutes(30),
        minutes: 30,
        created_at: noon(),
        updated_at: noon(),
    }
}

impl PlannedSessionService for ScriptedService {
    async fn plan_session(
        &self,
        _: &TaskEditReceipt,
        _: NewPlannedSession,
    ) -> Result<PlannedSession, TimeTrackingError> {
        Err(TimeTrackingError::Conflict("not scripted"))
    }

    async fn task_sessions(
        &self,
        _: &TaskViewReceipt,
        page: PlannedSessionPageRequest,
    ) -> Result<PlannedSessionPage, TimeTrackingError> {
        let mut script = self.0.lock().unwrap();
        script.listed_sessions = Some(page);
        let limit = usize::from(page.limit.unwrap_or(50));
        let sessions: Vec<PlannedSession> = script.sessions.iter().take(limit).cloned().collect();
        let next_cursor = (script.sessions.len() > limit)
            .then(|| sessions.last())
            .flatten()
            .map(|last| PlannedSessionCursor {
                starts_at: last.starts_at,
                id: last.id,
            });
        Ok(PlannedSessionPage {
            sessions,
            next_cursor,
        })
    }

    async fn sessions_between(
        &self,
        _: &MacroUserIdStr<'static>,
        range: SessionRange,
    ) -> Result<PlannedSessions, TimeTrackingError> {
        let mut script = self.0.lock().unwrap();
        script.range = Some(range);
        Ok(PlannedSessions {
            sessions: script.sessions.clone(),
            complete: false,
        })
    }

    async fn logged_between(
        &self,
        _: &MacroUserIdStr<'static>,
        _: DayRange,
    ) -> Result<LoggedEntries, TimeTrackingError> {
        Ok(LoggedEntries {
            entries: self.0.lock().unwrap().entries.clone(),
            complete: true,
        })
    }

    async fn session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<PlannedSession, TimeTrackingError> {
        Err(TimeTrackingError::NotFound("planned session"))
    }

    async fn move_session(
        &self,
        _: &MacroUserIdStr<'static>,
        session_id: Uuid,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
    ) -> Result<PlannedSession, TimeTrackingError> {
        Ok(PlannedSession {
            id: session_id,
            starts_at,
            ends_at,
            ..session(SESSION)
        })
    }

    async fn remove_session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<(), TimeTrackingError> {
        match self.0.lock().unwrap().remove {
            Some(error) => Err(error()),
            None => Ok(()),
        }
    }

    async fn log_session(
        &self,
        _: &MacroUserIdStr<'static>,
        session_id: Uuid,
        log: LogPlannedSession,
    ) -> Result<LoggedTime, TimeTrackingError> {
        if let Some(error) = self.0.lock().unwrap().log {
            return Err(error());
        }
        Ok(LoggedTime {
            entry: TimeEntry {
                id: session_id,
                note: log.note,
                ..entry(ENTRY, AUTHOR, 30)
            },
            total_minutes: 30,
        })
    }

    async fn release_task_sessions(
        &self,
        _: &str,
        _: chrono::DateTime<chrono::Utc>,
    ) -> Result<usize, TimeTrackingError> {
        Err(TimeTrackingError::Conflict("not scripted"))
    }
}

#[derive(Clone, Default)]
struct ScriptedService(Arc<Mutex<Script>>);

impl TimeTrackingService for ScriptedService {
    async fn list_entries(
        &self,
        _: &TaskViewReceipt,
        page: TimeEntryPageRequest,
    ) -> Result<TimeEntryPage, TimeTrackingError> {
        let mut script = self.0.lock().unwrap();
        script.listed = Some(page);
        let limit = usize::from(page.limit.unwrap_or(50));
        let entries: Vec<TimeEntry> = script.entries.iter().take(limit).cloned().collect();
        let next_cursor = (script.entries.len() > limit)
            .then(|| entries.last())
            .flatten()
            .map(|last| TimeEntryCursor {
                date: last.date,
                id: last.id,
            });
        Ok(TimeEntryPage {
            entries,
            total_minutes: 0,
            next_cursor,
        })
    }

    async fn log_entry(
        &self,
        receipt: &TaskEditReceipt,
        entry: NewTimeEntry,
    ) -> Result<LoggedTime, TimeTrackingError> {
        let logged = TimeEntry {
            id: entry.id.unwrap(),
            user_id: receipt.get_authenticated_user().unwrap().clone(),
            date: entry.date,
            minutes: entry.minutes,
            note: entry.note,
            ..self::entry(ENTRY, AUTHOR, entry.minutes)
        };
        self.0.lock().unwrap().entries.insert(0, logged.clone());
        Ok(LoggedTime {
            entry: logged,
            total_minutes: 0,
        })
    }

    async fn update_entry(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        _: TimeEntryChanges,
    ) -> Result<LoggedTime, TimeTrackingError> {
        Err(TimeTrackingError::NotAuthor)
    }

    async fn delete_entry(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<TaskTimeTotal, TimeTrackingError> {
        match self.0.lock().unwrap().delete {
            Some(error) => Err(error()),
            None => Ok(TaskTimeTotal { total_minutes: 0 }),
        }
    }

    async fn timer(&self, _: &MacroUserIdStr<'static>) -> Result<TimerState, TimeTrackingError> {
        Ok(TimerState {
            timer: self.0.lock().unwrap().timer.clone(),
            server_now: noon(),
        })
    }

    async fn start_timer(
        &self,
        _: &TaskEditReceipt,
        start: StartTimer,
    ) -> Result<StartedTimer, TimeTrackingError> {
        let mut script = self.0.lock().unwrap();
        script.started = Some(start);
        match (&script.timer, script.start_over_limit) {
            (Some(running), true) => Err(TimeTrackingError::TimerOverLimit(running.clone())),
            _ => Err(TimeTrackingError::Conflict("not scripted")),
        }
    }

    async fn stop_timer(
        &self,
        _: &MacroUserIdStr<'static>,
        stop: StopTimer,
    ) -> Result<StoppedTimer, TimeTrackingError> {
        let mut script = self.0.lock().unwrap();
        let stopped = script
            .timer
            .take()
            .filter(|timer| timer.id == stop.timer_id);
        let replaced_session_id = stopped.as_ref().and_then(|timer| timer.planned_session_id);
        Ok(StoppedTimer {
            logged: stopped.map(|timer| LoggedTime {
                entry: TimeEntry {
                    id: timer.id,
                    source: TimeEntrySource::Timer,
                    ..entry(TIMER, AUTHOR, 540)
                },
                total_minutes: 540,
            }),
            replaced_session_id,
        })
    }

    async fn discard_timer(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<(), TimeTrackingError> {
        self.0.lock().unwrap().timer = None;
        Ok(())
    }
}

/// Gives the author edit access to the task and everyone else view access;
/// nobody sees the hidden task.
struct AuthorEdits;

impl TimeTrackingAuthorizer for AuthorEdits {
    async fn authorize<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        if task_id == HIDDEN_TASK {
            return Err(AccessError::NotFound("task"));
        }
        let access_level = if user.as_ref() == AUTHOR {
            AccessLevel::Edit
        } else {
            AccessLevel::View
        };
        EntityAccessReceipt::try_new_authenticated_user(
            user.clone(),
            Entity {
                entity_id: task_id.to_string(),
                entity_type: EntityType::Document,
            },
            EntityPermission::AccessLevel { access_level },
        )
    }
}

#[derive(Clone, SimpleObject)]
struct TestEdges {
    available: bool,
}

impl SoupEntityEdges for TestEdges {
    type Property = String;
    type Notification = String;
    type NotificationFilter = String;
    type ActivityEvent = String;
    type TaskDependencyState = String;
    type EmailThreadEdges = TestEdges;
    type CrmRecordEdges = TestEdges;
    type InitiativeEdges = TestEdges;
    type AgentSessionEdges = TestEdges;
    type DocumentEdges = TestEdges;

    async fn resolve_task_dependencies(
        _: &Context<'_>,
        _: Uuid,
    ) -> async_graphql::Result<Option<String>> {
        Ok(None)
    }

    async fn resolve_dependent_tasks(
        _: &Context<'_>,
        _: Uuid,
    ) -> async_graphql::Result<Vec<String>> {
        Ok(Vec::new())
    }

    async fn resolve_blocker_tasks(
        _: &Context<'_>,
        _: Uuid,
    ) -> async_graphql::Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn from_entity(_: entity_kind::Entity<'static>) -> Self {
        Self { available: true }
    }

    fn document_edges(_: Uuid, _: bool) -> Self::DocumentEdges {
        Self { available: true }
    }

    fn initiative_edges(_: Uuid) -> Self::InitiativeEdges {
        Self { available: true }
    }

    fn email_thread_edges(_: Uuid) -> Self::EmailThreadEdges {
        Self { available: true }
    }

    fn crm_record_edges(_: entity_kind::Entity<'static>) -> Self::CrmRecordEdges {
        Self { available: true }
    }

    async fn resolve_email_cache_projection(
        &self,
        _: &Context<'_>,
        _: Uuid,
    ) -> async_graphql::Result<Option<String>> {
        Ok(None)
    }

    fn agent_session_edges(_: Uuid, _: Uuid) -> Self::AgentSessionEdges {
        Self { available: true }
    }

    async fn resolve_properties(&self, _: &Context<'_>) -> async_graphql::Result<Vec<String>> {
        Ok(Vec::new())
    }

    async fn resolve_notifications(
        &self,
        _: &Context<'_>,
        _: Option<String>,
        _: Option<i32>,
    ) -> async_graphql::Result<Vec<String>> {
        Ok(Vec::new())
    }

    async fn resolve_is_favorited(&self, _: &Context<'_>) -> async_graphql::Result<bool> {
        Ok(false)
    }

    async fn resolve_viewer_permission(
        &self,
        _: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_permission::GraphqlEntityPermission>> {
        Ok(None)
    }

    async fn resolve_share_provenance(
        &self,
        _: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_soup::GraphqlShareProvenance>> {
        Ok(None)
    }

    async fn resolve_activity(
        &self,
        _: &Context<'_>,
        _: Option<i32>,
    ) -> async_graphql::Result<Vec<String>> {
        Ok(Vec::new())
    }
}

struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn time_tracking(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<GraphqlTimeTracking<TestEdges>> {
        let user = graphql_common::require_authenticated_user(ctx)?;
        resolve_time_tracking(ctx, &user).await
    }

    async fn time_entries(
        &self,
        ctx: &Context<'_>,
        task_id: Option<String>,
        limit: Option<i32>,
        after: Option<String>,
    ) -> async_graphql::Result<GraphqlTimeEntryPage> {
        let task_id = task_id.as_deref().unwrap_or(TASK).parse().unwrap();
        load_time_entries(ctx, task_id, limit, after).await
    }

    async fn time_summary(
        &self,
        ctx: &Context<'_>,
        input: TimeSummaryInput,
    ) -> async_graphql::Result<GraphqlTimeSummary<TestEdges>> {
        let user = graphql_common::require_authenticated_user(ctx)?;
        resolve_time_summary(ctx, &user, input).await
    }

    async fn planned_sessions(
        &self,
        ctx: &Context<'_>,
        input: PlannedSessionsInput,
    ) -> async_graphql::Result<GraphqlPlannedSessionList<TestEdges>> {
        let user = graphql_common::require_authenticated_user(ctx)?;
        resolve_planned_sessions(ctx, &user, input).await
    }

    async fn task_planned_sessions(
        &self,
        ctx: &Context<'_>,
        task_id: async_graphql::ID,
        limit: Option<i32>,
        after: Option<String>,
        from: Option<String>,
    ) -> async_graphql::Result<GraphqlPlannedSessionPage<TestEdges>> {
        let user = graphql_common::require_authenticated_user(ctx)?;
        resolve_task_planned_sessions(ctx, &user, task_id, limit, after, from).await
    }

    async fn logged_time(
        &self,
        ctx: &Context<'_>,
        input: LoggedTimeInput,
    ) -> async_graphql::Result<crate::GraphqlLoggedTime<TestEdges>> {
        let user = graphql_common::require_authenticated_user(ctx)?;
        crate::resolve_logged_time(ctx, &user, input).await
    }
}

type TestSchema = Schema<QueryRoot, TimeTrackingMutationRoot<TestEdges>, EmptySubscription>;

fn schema() -> TestSchema {
    Schema::build(
        QueryRoot,
        TimeTrackingMutationRoot::default(),
        EmptySubscription,
    )
    .finish()
}

async fn execute(service: &ScriptedService, viewer: &str, query: &str) -> async_graphql::Response {
    let context = TimeTrackingGraphqlContext::new(Arc::new(service.clone()), Arc::new(AuthorEdits));
    schema()
        .execute(
            Request::new(query)
                .data(user(viewer))
                .data(time_entries_loader(context.clone(), user(viewer)))
                .data(context),
        )
        .await
}

fn error_code(response: &async_graphql::Response) -> Option<Value> {
    response
        .errors
        .first()?
        .extensions
        .as_ref()?
        .get("code")
        .cloned()
}

#[tokio::test]
async fn entries_say_which_the_viewer_may_change_and_page_by_an_opaque_cursor() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().entries =
        vec![entry(ENTRY, VIEWER, 30), entry(OTHER_ENTRY, AUTHOR, 45)];

    let first = execute(
        &service,
        VIEWER,
        "{ timeEntries(limit: 1) { entries { id userId minutes canEdit } nextCursor } }",
    )
    .await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    let data = first.data.into_json().unwrap();
    assert_eq!(data["timeEntries"]["entries"][0]["id"], ENTRY);
    assert_eq!(data["timeEntries"]["entries"][0]["canEdit"], true);
    let cursor = data["timeEntries"]["nextCursor"]
        .as_str()
        .unwrap()
        .to_string();

    let next = execute(
        &service,
        VIEWER,
        &format!(
            "{{ timeEntries(limit: 1, after: {}) {{ entries {{ id }} }} }}",
            serde_json::to_string(&cursor).unwrap()
        ),
    )
    .await;
    assert!(next.errors.is_empty(), "{:?}", next.errors);
    assert_eq!(
        service.0.lock().unwrap().listed.unwrap().after,
        Some(TimeEntryCursor {
            date: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
            id: ENTRY.parse().unwrap(),
        })
    );

    let others = execute(&service, AUTHOR, "{ timeEntries { entries { canEdit } } }").await;
    assert_eq!(
        others.data,
        value!({ "timeEntries": { "entries": [{ "canEdit": false }, { "canEdit": true }] } })
    );
}

#[tokio::test]
async fn one_batch_answers_each_task_and_refuses_only_the_hidden_one() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().entries = vec![entry(ENTRY, VIEWER, 30)];

    let response = execute(
        &service,
        VIEWER,
        &format!(
            r#"{{
                visible: timeEntries {{ entries {{ id }} }}
                hidden: timeEntries(taskId: "{HIDDEN_TASK}") {{ entries {{ id }} }}
            }}"#
        ),
    )
    .await;
    assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
    assert_eq!(error_code(&response), Some(Value::from("NOT_FOUND")));
    assert_eq!(
        response.data.into_json().unwrap()["visible"],
        serde_json::json!({ "entries": [{ "id": ENTRY }] })
    );
}

const LOG: &str = r#"mutation {
    logTime(input: {
        id: "0196a000-0000-7000-8000-000000000001",
        taskId: "00000000-0000-0000-0000-0000000000a1",
        date: "2026-11-20",
        minutes: 90,
    }) { entry { id minutes source canEdit } }
}"#;

#[tokio::test]
async fn logging_needs_edit_access_on_the_task() {
    let service = ScriptedService::default();

    let refused = execute(&service, VIEWER, LOG).await;
    assert_eq!(error_code(&refused), Some(Value::from("FORBIDDEN")));
    assert!(service.0.lock().unwrap().entries.is_empty());

    let logged = execute(&service, AUTHOR, LOG).await;
    assert!(logged.errors.is_empty(), "{:?}", logged.errors);
    assert_eq!(
        logged.data,
        value!({ "logTime": { "entry": {
            "id": ENTRY, "minutes": 90, "source": "MANUAL", "canEdit": true,
        } } })
    );
}

const DELETE: &str = r#"mutation {
    deleteTimeEntry(input: {
        id: "0196a000-0000-7000-8000-000000000001",
        taskId: "00000000-0000-0000-0000-0000000000a1",
    }) { deletedEntryId }
}"#;

#[tokio::test]
async fn deleting_an_entry_that_is_already_gone_settles_as_deleted() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().delete = Some(|| TimeTrackingError::NotFound("time entry"));

    let response = execute(&service, AUTHOR, DELETE).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "deleteTimeEntry": { "deletedEntryId": ENTRY } })
    );
}

#[tokio::test]
async fn deleting_keeps_every_other_refusal() {
    let cases: [(Refusal, &str); 3] = [
        (|| TimeTrackingError::NotAuthor, "NOT_AUTHOR"),
        (|| TimeTrackingError::NotFound("time tracking"), "NOT_FOUND"),
        (|| TimeTrackingError::Busy, "UNAVAILABLE"),
    ];
    for (error, code) in cases {
        let service = ScriptedService::default();
        service.0.lock().unwrap().delete = Some(error);
        let response = execute(&service, AUTHOR, DELETE).await;
        assert_eq!(error_code(&response), Some(Value::from(code)));
    }
}

#[tokio::test]
async fn a_start_refused_for_a_timer_past_the_limit_names_that_timer() {
    let service = ScriptedService::default();
    {
        let mut script = service.0.lock().unwrap();
        script.timer = Some(timer());
        script.start_over_limit = true;
    }

    let response = execute(
        &service,
        AUTHOR,
        r#"mutation { startTimer(input: {
            id: "0196a000-0000-7000-8000-0000000000f2",
            taskId: "00000000-0000-0000-0000-0000000000a1",
        }) { timeTracking { id } } }"#,
    )
    .await;
    let extensions = response.errors[0].extensions.as_ref().unwrap();
    assert_eq!(
        extensions.get("code"),
        Some(&Value::from("TIMER_OVER_LIMIT"))
    );
    assert_eq!(
        extensions.get("timer"),
        Some(&value!({
            "id": TIMER,
            "taskId": TASK,
            "startedAt": timer().started_at.to_rfc3339(),
        }))
    );
}

#[tokio::test]
async fn the_viewers_time_tracking_is_one_record_that_a_stop_clears() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().timer = Some(timer());

    let read = execute(
        &service,
        AUTHOR,
        "{ timeTracking { id runningTimer { id taskId } serverNow } }",
    )
    .await;
    assert_eq!(
        read.data,
        value!({ "timeTracking": {
            "id": AUTHOR,
            "runningTimer": { "id": TIMER, "taskId": TASK },
            "serverNow": noon().to_rfc3339(),
        } })
    );

    let stopped = execute(
        &service,
        AUTHOR,
        r#"mutation { stopTimer(input: { timerId: "0196a000-0000-7000-8000-0000000000f1" }) {
            timeTracking { id runningTimer { id } }
            entry { id source minutes }
        } }"#,
    )
    .await;
    assert!(stopped.errors.is_empty(), "{:?}", stopped.errors);
    assert_eq!(
        stopped.data,
        value!({ "stopTimer": {
            "timeTracking": { "id": AUTHOR, "runningTimer": null },
            "entry": { "id": TIMER, "source": "TIMER", "minutes": 540 },
        } })
    );

    let discarded = execute(
        &service,
        AUTHOR,
        r#"mutation { discardTimer(timerId: "0196a000-0000-7000-8000-0000000000f1") {
            timeTracking { runningTimer { id } }
        } }"#,
    )
    .await;
    assert_eq!(
        discarded.data,
        value!({ "discardTimer": { "timeTracking": { "runningTimer": null } } })
    );
}

#[tokio::test]
async fn a_timer_started_from_a_session_names_it_until_the_stop_replaces_it() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().timer = Some(RunningTimer {
        planned_session_id: Some(SESSION.parse().unwrap()),
        ..timer()
    });

    let read = execute(
        &service,
        AUTHOR,
        "{ timeTracking { runningTimer { id plannedSessionId } } }",
    )
    .await;
    let stopped = execute(
        &service,
        AUTHOR,
        r#"mutation { stopTimer(input: { timerId: "0196a000-0000-7000-8000-0000000000f1" }) {
            entry { id }
            replacedSessionId
        } }"#,
    )
    .await;

    assert_eq!(
        read.data,
        value!({ "timeTracking": { "runningTimer": { "id": TIMER, "plannedSessionId": SESSION } } })
    );
    assert!(stopped.errors.is_empty(), "{:?}", stopped.errors);
    assert_eq!(
        stopped.data,
        value!({ "stopTimer": { "entry": { "id": TIMER }, "replacedSessionId": SESSION } })
    );
}

#[tokio::test]
async fn a_start_passes_the_session_it_works_from_and_refuses_a_malformed_one() {
    let service = ScriptedService::default();

    execute(
        &service,
        AUTHOR,
        r#"mutation { startTimer(input: {
            id: "0196a000-0000-7000-8000-0000000000f2",
            taskId: "00000000-0000-0000-0000-0000000000a1",
            plannedSessionId: "0196a000-0000-7000-8000-0000000000c1",
        }) { timeTracking { id } } }"#,
    )
    .await;
    let received = service.0.lock().unwrap().started.take();
    let malformed = execute(
        &service,
        AUTHOR,
        r#"mutation { startTimer(input: {
            id: "0196a000-0000-7000-8000-0000000000f2",
            taskId: "00000000-0000-0000-0000-0000000000a1",
            plannedSessionId: "tomorrow",
        }) { timeTracking { id } } }"#,
    )
    .await;

    assert_eq!(
        received.and_then(|start| start.planned_session_id),
        Some(SESSION.parse().unwrap())
    );
    assert!(
        malformed.errors[0].message.contains("plannedSessionId"),
        "{:?}",
        malformed.errors
    );
    assert_eq!(service.0.lock().unwrap().started, None);
}

#[tokio::test]
async fn an_edit_by_someone_else_is_refused_as_not_author() {
    let response = execute(
        &ScriptedService::default(),
        VIEWER,
        r#"mutation { updateTimeEntry(input: {
            id: "0196a000-0000-7000-8000-000000000001", minutes: 5,
        }) { entry { id } } }"#,
    )
    .await;
    assert_eq!(error_code(&response), Some(Value::from("NOT_AUTHOR")));
}

const PROJECT: &str = "01a1fa5b-0000-7000-8000-000000000001";

/// What one summary request reached the domain with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AskedSummary {
    user: String,
    scope: &'static str,
    project: Option<(String, EntityType)>,
    period: TimePeriod,
    breakdown: TimeBreakdown,
}

/// Answers one summary of each grouping kind and records each request.
#[derive(Clone, Default)]
struct ScriptedReports(Arc<Mutex<Vec<AskedSummary>>>);

impl TimeReportService for ScriptedReports {
    async fn summary(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: TimeScope,
        period: TimePeriod,
        breakdown: TimeBreakdown,
    ) -> Result<TimeSummary, TimeTrackingError> {
        let project = match &scope {
            TimeScope::Project(receipt) => Some((
                receipt.entity().entity_id.clone(),
                receipt.entity().entity_type,
            )),
            TimeScope::Mine | TimeScope::Team => None,
        };
        self.0.lock().unwrap().push(AskedSummary {
            user: user_id.as_ref().to_string(),
            scope: scope.name(),
            project,
            period,
            breakdown,
        });
        Ok(TimeSummary {
            from: period.from(),
            to: period.to(),
            total_minutes: 90,
            task_count: 1,
            scope_task_count: Some(3),
            complete: false,
            groups: vec![TimeGroup {
                key: TimeGroupKey::Person {
                    user_id: user(AUTHOR),
                },
                minutes: 90,
                task_count: 1,
                rows: vec![TimeTotal {
                    key: TimeGroupKey::Day {
                        date: period.from(),
                    },
                    minutes: 90,
                }],
            }],
            then_totals: vec![TimeTotal {
                key: TimeGroupKey::Task {
                    task_id: TASK.to_string(),
                },
                minutes: 90,
            }],
        })
    }

    async fn export(
        &self,
        _: &MacroUserIdStr<'static>,
        _: TimeScope,
        _: TimePeriod,
    ) -> Result<TimeExport, TimeTrackingError> {
        unimplemented!("the web downloads exports over REST")
    }
}

/// The viewer may view the project; nobody else may.
struct ViewerSeesProject;

impl TimeReportAuthorizer for ViewerSeesProject {
    async fn authorize_project(
        &self,
        user: &MacroUserIdStr<'static>,
        project_id: Uuid,
    ) -> Result<EntityAccessReceipt<ViewAccessLevel>, AccessError> {
        if user.as_ref() != VIEWER {
            return Err(AccessError::NotFound("initiative"));
        }
        EntityAccessReceipt::try_new_authenticated_user(
            user.clone(),
            Entity {
                entity_id: project_id.to_string(),
                entity_type: EntityType::Initiative,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
    }
}

async fn execute_report(
    reports: &ScriptedReports,
    viewer: &str,
    query: &str,
) -> async_graphql::Response {
    schema()
        .execute(
            Request::new(query)
                .data(user(viewer))
                .data(TimeReportGraphqlContext::new(
                    Arc::new(reports.clone()),
                    Arc::new(ViewerSeesProject),
                )),
        )
        .await
}

const SUMMARY_FIELDS: &str = "from to totalMinutes taskCount scopeTaskCount complete \
    groups { key { by userId taskId date } minutes taskCount rows { key { by date } minutes } } \
    thenTotals { key { by taskId } minutes }";

#[tokio::test]
async fn a_project_summary_reaches_the_domain_with_the_projects_receipt() {
    let reports = ScriptedReports::default();

    let response = execute_report(
        &reports,
        VIEWER,
        &format!(
            r#"{{ timeSummary(input: {{ scope: PROJECT, projectId: "{PROJECT}", from: "2026-11-01", to: "2026-11-30", groupBy: PERSON, thenBy: DAY }}) {{ {SUMMARY_FIELDS} }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "timeSummary": {
            "from": "2026-11-01",
            "to": "2026-11-30",
            "totalMinutes": 90,
            "taskCount": 1,
            "scopeTaskCount": 3,
            "complete": false,
            "groups": [{
                "key": { "by": "PERSON", "userId": AUTHOR, "taskId": null, "date": null },
                "minutes": 90,
                "taskCount": 1,
                "rows": [{ "key": { "by": "DAY", "date": "2026-11-01" }, "minutes": 90 }],
            }],
            "thenTotals": [{ "key": { "by": "TASK", "taskId": TASK }, "minutes": 90 }],
        } })
    );
    let asked = reports.0.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].user, VIEWER);
    assert_eq!(
        asked[0].project,
        Some((PROJECT.to_string(), EntityType::Initiative))
    );
    assert_eq!(
        asked[0].breakdown,
        TimeBreakdown::new(TimeGrouping::Person, Some(TimeGrouping::Day)).unwrap()
    );
}

#[tokio::test]
async fn a_project_the_viewer_cannot_see_is_not_found() {
    let reports = ScriptedReports::default();

    let response = execute_report(
        &reports,
        AUTHOR,
        &format!(
            r#"{{ timeSummary(input: {{ scope: PROJECT, projectId: "{PROJECT}", from: "2026-11-01", to: "2026-11-30", groupBy: TASK }}) {{ totalMinutes }} }}"#
        ),
    )
    .await;

    assert_eq!(error_code(&response), Some(Value::from("NOT_FOUND")));
    assert_eq!(response.errors[0].message, "project not found");
    assert!(reports.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_summary_outside_its_bounds_is_bad_input() {
    let reports = ScriptedReports::default();

    for input in [
        r#"scope: PROJECT, from: "2026-11-01", to: "2026-11-30", groupBy: TASK"#.to_string(),
        format!(
            r#"scope: TEAM, projectId: "{PROJECT}", from: "2026-11-01", to: "2026-11-30", groupBy: TASK"#
        ),
        r#"scope: MINE, from: "2026-01-01", to: "2027-01-02", groupBy: DAY"#.to_string(),
        r#"scope: MINE, from: "2026-11-30", to: "2026-11-01", groupBy: DAY"#.to_string(),
        r#"scope: MINE, from: "Nov 1", to: "2026-11-30", groupBy: DAY"#.to_string(),
        r#"scope: MINE, from: "2026-11-01", to: "2026-11-30", groupBy: DAY, thenBy: DAY"#
            .to_string(),
    ] {
        let response = execute_report(
            &reports,
            VIEWER,
            &format!("{{ timeSummary(input: {{ {input} }}) {{ totalMinutes }} }}"),
        )
        .await;
        assert_eq!(
            error_code(&response),
            Some(Value::from("BAD_USER_INPUT")),
            "{input}"
        );
    }
    assert!(reports.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_viewers_own_and_team_summaries_pass_no_project() {
    let reports = ScriptedReports::default();

    for scope in ["MINE", "TEAM"] {
        let response = execute_report(
            &reports,
            VIEWER,
            &format!(
                r#"{{ timeSummary(input: {{ scope: {scope}, from: "2026-11-23", to: "2026-11-29", groupBy: TASK, thenBy: DAY }}) {{ totalMinutes }} }}"#
            ),
        )
        .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
    }
    let scopes: Vec<(&str, Option<(String, EntityType)>)> = reports
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|asked| (asked.scope, asked.project.clone()))
        .collect();
    assert_eq!(scopes, [("mine", None), ("team", None)]);
}

#[tokio::test]
async fn the_calendar_reads_the_viewers_sessions_over_the_span_it_asked_for() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().sessions = vec![session(SESSION)];

    let response = execute(
        &service,
        AUTHOR,
        r#"{ plannedSessions(input: { from: "2026-11-16T00:00:00-05:00", to: "2026-11-23T00:00:00-05:00" }) {
            sessions { id taskId startsAt endsAt minutes createdAt updatedAt }
            complete
        } }"#,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "plannedSessions": {
            "sessions": [{
                "id": SESSION,
                "taskId": TASK,
                "startsAt": "2026-11-20T12:00:00+00:00",
                "endsAt": "2026-11-20T12:30:00+00:00",
                "minutes": 30,
                "createdAt": "2026-11-20T12:00:00+00:00",
                "updatedAt": "2026-11-20T12:00:00+00:00",
            }],
            "complete": false,
        } })
    );
    let range = service.0.lock().unwrap().range.unwrap();
    assert_eq!(
        range.from(),
        Utc.with_ymd_and_hms(2026, 11, 16, 5, 0, 0).unwrap()
    );
    assert_eq!(
        range.to(),
        Utc.with_ymd_and_hms(2026, 11, 23, 5, 0, 0).unwrap()
    );
}

#[tokio::test]
async fn a_span_or_days_the_domain_refuses_are_bad_input() {
    let service = ScriptedService::default();

    for query in [
        r#"{ plannedSessions(input: { from: "monday", to: "2026-11-23T00:00:00Z" }) { complete } }"#,
        r#"{ plannedSessions(input: { from: "2026-01-01T00:00:00Z", to: "2026-06-01T00:00:00Z" }) { complete } }"#,
        r#"{ loggedTime(input: { from: "2026-11-23", to: "2026-11-16" }) { complete } }"#,
    ] {
        let response = execute(&service, AUTHOR, query).await;
        assert_eq!(
            error_code(&response),
            Some(Value::from("BAD_USER_INPUT")),
            "{query}"
        );
    }
}

#[tokio::test]
async fn a_tasks_sessions_page_by_an_opaque_cursor_and_a_hidden_task_is_not_found() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().sessions = vec![session(SESSION), session(OTHER_SESSION)];

    let first = execute(
        &service,
        AUTHOR,
        &format!(r#"{{ taskPlannedSessions(taskId: "{TASK}", limit: 1) {{ sessions {{ id }} nextCursor }} }}"#),
    )
    .await;
    assert!(first.errors.is_empty(), "{:?}", first.errors);
    let data = first.data.into_json().unwrap();
    assert_eq!(data["taskPlannedSessions"]["sessions"][0]["id"], SESSION);
    let cursor = data["taskPlannedSessions"]["nextCursor"]
        .as_str()
        .unwrap()
        .to_string();

    let next = execute(
        &service,
        AUTHOR,
        &format!(
            r#"{{ taskPlannedSessions(taskId: "{TASK}", limit: 1, after: {}) {{ sessions {{ id }} }} }}"#,
            serde_json::to_string(&cursor).unwrap()
        ),
    )
    .await;
    assert!(next.errors.is_empty(), "{:?}", next.errors);
    assert_eq!(
        service.0.lock().unwrap().listed_sessions.unwrap().after,
        Some(PlannedSessionCursor {
            starts_at: noon(),
            id: SESSION.parse().unwrap(),
        })
    );

    let hidden = execute(
        &service,
        AUTHOR,
        &format!(r#"{{ taskPlannedSessions(taskId: "{HIDDEN_TASK}") {{ sessions {{ id }} }} }}"#),
    )
    .await;
    assert_eq!(error_code(&hidden), Some(Value::from("NOT_FOUND")));
}

#[tokio::test]
async fn a_tasks_sessions_from_an_instant_reach_the_service_and_an_unreadable_one_is_refused() {
    let service = ScriptedService::default();

    let listed = execute(
        &service,
        AUTHOR,
        &format!(
            r#"{{ taskPlannedSessions(taskId: "{TASK}", from: "2026-11-20T05:00:00-05:00") {{ sessions {{ id }} }} }}"#
        ),
    )
    .await;
    assert!(listed.errors.is_empty(), "{:?}", listed.errors);
    assert_eq!(
        service.0.lock().unwrap().listed_sessions.unwrap().from,
        Some(
            Utc.with_ymd_and_hms(2026, 11, 20, 10, 0, 0)
                .single()
                .unwrap()
        )
    );

    let refused = execute(
        &service,
        AUTHOR,
        &format!(
            r#"{{ taskPlannedSessions(taskId: "{TASK}", from: "today") {{ sessions {{ id }} }} }}"#
        ),
    )
    .await;
    assert_eq!(error_code(&refused), Some(Value::from("BAD_USER_INPUT")));
}

const DELETE_SESSION: &str = r#"mutation {
    deletePlannedSession(input: {
        id: "0196a000-0000-7000-8000-0000000000c1",
        taskId: "00000000-0000-0000-0000-0000000000a1",
    }) { deletedSessionId }
}"#;

#[tokio::test]
async fn removing_a_session_that_is_already_gone_settles_as_removed() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().remove = Some(|| TimeTrackingError::NotFound("planned session"));

    let response = execute(&service, AUTHOR, DELETE_SESSION).await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "deletePlannedSession": { "deletedSessionId": SESSION } })
    );
}

#[tokio::test]
async fn removing_keeps_every_other_refusal() {
    let cases: [(Refusal, &str); 3] = [
        (|| TimeTrackingError::NotFound("task"), "NOT_FOUND"),
        (|| TimeTrackingError::NotFound("time tracking"), "NOT_FOUND"),
        (|| TimeTrackingError::Busy, "UNAVAILABLE"),
    ];
    for (error, code) in cases {
        let service = ScriptedService::default();
        service.0.lock().unwrap().remove = Some(error);
        let response = execute(&service, AUTHOR, DELETE_SESSION).await;
        assert_eq!(error_code(&response), Some(Value::from(code)));
    }
}

const LOG_SESSION: &str = r#"mutation {
    logPlannedSession(input: {
        id: "0196a000-0000-7000-8000-0000000000c1",
        timeZone: "Europe/Paris",
        note: "review",
    }) { entry { id note canEdit } replacedSessionId }
}"#;

#[tokio::test]
async fn logging_a_session_replies_with_the_entry_that_kept_its_id() {
    let service = ScriptedService::default();

    let response = execute(&service, AUTHOR, LOG_SESSION).await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "logPlannedSession": {
            "entry": { "id": SESSION, "note": "review", "canEdit": true },
            "replacedSessionId": SESSION,
        } })
    );
}

#[tokio::test]
async fn a_planner_without_edit_access_is_forbidden_to_log() {
    let service = ScriptedService::default();
    service.0.lock().unwrap().log = Some(|| TimeTrackingError::Forbidden);

    let response = execute(&service, AUTHOR, LOG_SESSION).await;

    assert_eq!(error_code(&response), Some(Value::from("FORBIDDEN")));
}

#[tokio::test]
async fn a_move_with_a_time_that_is_not_rfc_3339_is_bad_input() {
    let service = ScriptedService::default();

    let response = execute(
        &service,
        AUTHOR,
        r#"mutation { updatePlannedSession(input: {
            id: "0196a000-0000-7000-8000-0000000000c1", startsAt: "9am", endsAt: "2026-11-21T10:00:00Z",
        }) { session { id } } }"#,
    )
    .await;

    assert_eq!(error_code(&response), Some(Value::from("BAD_USER_INPUT")));
}
