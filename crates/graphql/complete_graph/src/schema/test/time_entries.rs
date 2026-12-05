use ::time_tracking_core::planned::DayRange;
use ::time_tracking_core::planned::LogPlannedSession;
use ::time_tracking_core::planned::LoggedEntries;
use ::time_tracking_core::planned::NewPlannedSession;
use ::time_tracking_core::planned::PlannedSession;
use ::time_tracking_core::planned::PlannedSessionPage;
use ::time_tracking_core::planned::PlannedSessionPageRequest;
use ::time_tracking_core::planned::PlannedSessions;
use ::time_tracking_core::planned::SessionRange;
use ::time_tracking_core::service::planned::PlannedSessionService;
use chrono::{NaiveDate, TimeZone};
use graphql_time_tracking::{
    TimeReportAuthorizer, TimeReportGraphqlContext, TimeTrackingAuthorizer,
    TimeTrackingGraphqlContext,
};
use {
    ::time_tracking_core::models::LoggedTime, ::time_tracking_core::models::NewTimeEntry,
    ::time_tracking_core::models::RunningTimer, ::time_tracking_core::models::StartTimer,
    ::time_tracking_core::models::StartedTimer, ::time_tracking_core::models::StopTimer,
    ::time_tracking_core::models::StoppedTimer, ::time_tracking_core::models::TaskTimeTotal,
    ::time_tracking_core::models::TimeEntry, ::time_tracking_core::models::TimeEntryChanges,
    ::time_tracking_core::models::TimeEntryPage,
    ::time_tracking_core::models::TimeEntryPageRequest,
    ::time_tracking_core::models::TimeEntrySource, ::time_tracking_core::models::TimeTrackingError,
    ::time_tracking_core::models::TimerState, ::time_tracking_core::service::TaskEditReceipt,
    ::time_tracking_core::service::TaskViewReceipt,
    ::time_tracking_core::service::TimeTrackingService,
};
use {
    ::time_tracking_core::report::TimeBreakdown, ::time_tracking_core::report::TimeExport,
    ::time_tracking_core::report::TimeGroup, ::time_tracking_core::report::TimeGroupKey,
    ::time_tracking_core::report::TimePeriod, ::time_tracking_core::report::TimeScope,
    ::time_tracking_core::report::TimeSummary,
    ::time_tracking_core::report_service::TimeReportService,
};

use super::*;

const TASK_ID: Uuid = Uuid::from_u128(0x7a5c);
const ENTRY_ID: Uuid = Uuid::from_u128(0xe17);
const TIMER_ID: Uuid = Uuid::from_u128(0x71e);
const SESSION_ID: Uuid = Uuid::from_u128(0x5e55);
const OTHER_TASK_ID: Uuid = Uuid::from_u128(0x7a5d);
const OTHER_SESSION_ID: Uuid = Uuid::from_u128(0x5e56);

fn soup_task(id: Uuid) -> SoupItem<()> {
    match soup_document(id) {
        SoupItem::Document(mut document) => {
            document.sub_type = Some(soup_types::document::SoupDocumentSubType::Task {
                is_completed: false,
            });
            SoupItem::Document(document)
        }
        other => other,
    }
}

fn noon() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc
        .with_ymd_and_hms(2026, 11, 20, 12, 0, 0)
        .unwrap()
}

fn entry(id: Uuid, minutes: u16) -> TimeEntry {
    TimeEntry {
        id,
        task_id: TASK_ID.to_string(),
        user_id: MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap(),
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

/// Answers reads with one entry and one running timer, and logs what it is given.
struct OneTaskTime;

impl TimeTrackingService for OneTaskTime {
    async fn list_entries(
        &self,
        receipt: &TaskViewReceipt,
        _: TimeEntryPageRequest,
    ) -> Result<TimeEntryPage, TimeTrackingError> {
        assert_eq!(receipt.entity().entity_id, TASK_ID.to_string());
        Ok(TimeEntryPage {
            entries: vec![entry(ENTRY_ID, 90)],
            total_minutes: 90,
            next_cursor: None,
        })
    }

    async fn log_entry(
        &self,
        _: &TaskEditReceipt,
        logged: NewTimeEntry,
    ) -> Result<LoggedTime, TimeTrackingError> {
        Ok(LoggedTime {
            entry: entry(logged.id.unwrap(), logged.minutes),
            total_minutes: 90 + u32::from(logged.minutes),
        })
    }

    async fn update_entry(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        _: TimeEntryChanges,
    ) -> Result<LoggedTime, TimeTrackingError> {
        unimplemented!()
    }

    async fn delete_entry(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<TaskTimeTotal, TimeTrackingError> {
        unimplemented!()
    }

    async fn timer(&self, _: &MacroUserIdStr<'static>) -> Result<TimerState, TimeTrackingError> {
        Ok(TimerState {
            timer: Some(RunningTimer {
                id: TIMER_ID,
                task_id: TASK_ID.to_string(),
                started_at: noon(),
                planned_session_id: None,
            }),
            server_now: noon(),
        })
    }

    async fn start_timer(
        &self,
        _: &TaskEditReceipt,
        _: StartTimer,
    ) -> Result<StartedTimer, TimeTrackingError> {
        unimplemented!()
    }

    async fn stop_timer(
        &self,
        _: &MacroUserIdStr<'static>,
        _: StopTimer,
    ) -> Result<StoppedTimer, TimeTrackingError> {
        unimplemented!()
    }

    async fn discard_timer(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<(), TimeTrackingError> {
        unimplemented!()
    }
}

fn session(id: Uuid) -> PlannedSession {
    PlannedSession {
        id,
        task_id: TASK_ID.to_string(),
        user_id: MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap(),
        starts_at: noon(),
        ends_at: noon() + chrono::TimeDelta::minutes(30),
        minutes: 30,
        created_at: noon(),
        updated_at: noon(),
    }
}

/// Answers every list with one session or entry on the task, and plans what it is given.
impl PlannedSessionService for OneTaskTime {
    async fn plan_session(
        &self,
        receipt: &TaskEditReceipt,
        planned: NewPlannedSession,
    ) -> Result<PlannedSession, TimeTrackingError> {
        assert_eq!(receipt.entity().entity_id, TASK_ID.to_string());
        Ok(PlannedSession {
            starts_at: planned.starts_at,
            ends_at: planned.ends_at,
            ..session(planned.id.unwrap())
        })
    }

    async fn task_sessions(
        &self,
        receipt: &TaskViewReceipt,
        _: PlannedSessionPageRequest,
    ) -> Result<PlannedSessionPage, TimeTrackingError> {
        assert_eq!(receipt.entity().entity_id, TASK_ID.to_string());
        Ok(PlannedSessionPage {
            sessions: vec![session(SESSION_ID)],
            next_cursor: None,
        })
    }

    async fn sessions_between(
        &self,
        _: &MacroUserIdStr<'static>,
        _: SessionRange,
    ) -> Result<PlannedSessions, TimeTrackingError> {
        Ok(PlannedSessions {
            sessions: vec![
                session(SESSION_ID),
                PlannedSession {
                    task_id: OTHER_TASK_ID.to_string(),
                    ..session(OTHER_SESSION_ID)
                },
            ],
            complete: true,
        })
    }

    async fn logged_between(
        &self,
        _: &MacroUserIdStr<'static>,
        _: DayRange,
    ) -> Result<LoggedEntries, TimeTrackingError> {
        Ok(LoggedEntries {
            entries: vec![entry(ENTRY_ID, 90), entry(Uuid::from_u128(0xe19), 15)],
            complete: true,
        })
    }

    async fn session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<PlannedSession, TimeTrackingError> {
        unimplemented!("the web reads sessions in lists")
    }

    async fn move_session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        _: chrono::DateTime<chrono::Utc>,
        _: chrono::DateTime<chrono::Utc>,
    ) -> Result<PlannedSession, TimeTrackingError> {
        unimplemented!()
    }

    async fn remove_session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<(), TimeTrackingError> {
        unimplemented!()
    }

    async fn log_session(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        _: LogPlannedSession,
    ) -> Result<LoggedTime, TimeTrackingError> {
        unimplemented!()
    }

    async fn release_task_sessions(
        &self,
        _: &str,
        _: chrono::DateTime<chrono::Utc>,
    ) -> Result<usize, TimeTrackingError> {
        unimplemented!("only the task close consumer releases sessions")
    }
}

/// The viewer edits every task.
struct EditsEveryTask;

impl TimeTrackingAuthorizer for EditsEveryTask {
    async fn authorize<T: RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        task_id: &str,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        EntityAccessReceipt::try_new_authenticated_user(
            user.clone(),
            entity_access_core::models::Entity {
                entity_id: task_id.to_owned(),
                entity_type: EntityType::Document,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Edit,
            },
        )
    }
}

impl TimeReportAuthorizer for EditsEveryTask {
    async fn authorize_project(
        &self,
        user: &MacroUserIdStr<'static>,
        project_id: Uuid,
    ) -> Result<EntityAccessReceipt<entity_access_core::models::ViewAccessLevel>, AccessError> {
        EntityAccessReceipt::try_new_authenticated_user(
            user.clone(),
            entity_access_core::models::Entity {
                entity_id: project_id.to_string(),
                entity_type: EntityType::Initiative,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
    }
}

async fn execute_time_query(harness: &TestHarness, query: &str) -> async_graphql::Response {
    let viewer = MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap();
    let context = TimeTrackingGraphqlContext::new(Arc::new(OneTaskTime), Arc::new(EditsEveryTask));
    harness
        .schema
        .execute(
            harness
                .request(query, authenticated_parts())
                .data(viewer.clone())
                .data(graphql_time_tracking::time_entries_loader(
                    context.clone(),
                    viewer,
                ))
                .data(context),
        )
        .await
}

#[tokio::test]
async fn a_task_lists_its_entries_and_the_viewer_reads_their_timer_with_its_task() {
    let harness = harness();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID)]);

    let response = execute_time_query(
        &harness,
        &format!(
            r#"{{ user {{
                id
                soupEntity(input: {{ entityType: DOCUMENT, entityId: "{TASK_ID}" }}) {{
                    __typename id
                    ... on GraphqlSoupDocument {{
                        timeEntries {{ entries {{ id taskId minutes canEdit }} nextCursor }}
                    }}
                }}
                timeTracking {{
                    id
                    serverNow
                    runningTimer {{ id taskId task {{ __typename id name }} }}
                }}
            }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["user"]["soupEntity"]["timeEntries"],
        serde_json::json!({
            "entries": [{
                "id": ENTRY_ID.to_string(),
                "taskId": TASK_ID.to_string(),
                "minutes": 90,
                "canEdit": true,
            }],
            "nextCursor": null,
        })
    );
    let tracking = &data["user"]["timeTracking"];
    assert_eq!(tracking["id"], VALID_USER_ID);
    assert_eq!(tracking["serverNow"], noon().to_rfc3339());
    assert_eq!(tracking["runningTimer"]["id"], TIMER_ID.to_string());
    assert_eq!(
        tracking["runningTimer"]["task"],
        serde_json::json!({
            "__typename": "GraphqlSoupDocument",
            "id": TASK_ID.to_string(),
            "name": format!("Document {TASK_ID}"),
        })
    );
}

#[tokio::test]
async fn logging_time_replies_with_the_task_read_from_the_primary() {
    let harness = harness();
    // The replica has not seen the task; only the primary answers.
    harness.soup_service.set_raw_response(Vec::new());
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID)]);
    let logged = Uuid::from_u128(0xe18);

    let response = execute_time_query(
        &harness,
        &format!(
            r#"mutation {{ logTime(input: {{
                id: "{logged}", taskId: "{TASK_ID}", date: "2026-11-20", minutes: 30,
            }}) {{
                entry {{ id minutes canEdit }}
                task {{ __typename id timeEntries {{ entries {{ id }} }} }}
            }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        serde_json::json!({ "logTime": {
            "entry": { "id": logged.to_string(), "minutes": 30, "canEdit": true },
            "task": {
                "__typename": "GraphqlSoupDocument",
                "id": TASK_ID.to_string(),
                "timeEntries": { "entries": [{ "id": ENTRY_ID.to_string() }] },
            },
        } })
    );
}

#[tokio::test]
async fn a_document_that_is_not_a_task_has_no_entries_and_reads_none() {
    let harness = harness();
    let note = Uuid::from_u128(0x2073);
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_document(note)]);

    // `OneTaskTime` asserts every list it serves is the task's: a read for
    // the note would fail the request.
    let response = execute_time_query(
        &harness,
        &format!(
            r#"{{ user {{ soupEntity(input: {{ entityType: DOCUMENT, entityId: "{note}" }}) {{
                __typename id ... on GraphqlSoupDocument {{ timeEntries {{ entries {{ id }} nextCursor }} }}
            }} }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["user"]["soupEntity"]["timeEntries"],
        serde_json::json!({ "entries": [], "nextCursor": null })
    );
}

#[tokio::test]
async fn the_viewers_week_reads_every_sessions_task_in_one_batch() {
    let harness = harness();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID), soup_task(OTHER_TASK_ID)]);

    let response = execute_time_query(
        &harness,
        r#"{ user {
            plannedSessions(input: { from: "2026-11-16T00:00:00Z", to: "2026-11-23T00:00:00Z" }) {
                sessions { id taskId minutes task { __typename id name } }
                complete
            }
        } }"#,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let task = |id: Uuid| {
        serde_json::json!({
            "__typename": "GraphqlSoupDocument",
            "id": id.to_string(),
            "name": format!("Document {id}"),
        })
    };
    assert_eq!(
        response.data.into_json().unwrap()["user"]["plannedSessions"],
        serde_json::json!({
            "sessions": [
                {
                    "id": SESSION_ID.to_string(),
                    "taskId": TASK_ID.to_string(),
                    "minutes": 30,
                    "task": task(TASK_ID),
                },
                {
                    "id": OTHER_SESSION_ID.to_string(),
                    "taskId": OTHER_TASK_ID.to_string(),
                    "minutes": 30,
                    "task": task(OTHER_TASK_ID),
                },
            ],
            "complete": true,
        })
    );
    assert_eq!(
        harness
            .primary_soup_service
            .raw_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

#[tokio::test]
async fn logged_time_lists_each_task_once_and_a_tasks_panel_lists_the_viewers_sessions() {
    let harness = harness();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID)]);

    let response = execute_time_query(
        &harness,
        &format!(
            r#"{{ user {{
                loggedTime(input: {{ from: "2026-11-16", to: "2026-11-22" }}) {{
                    entries {{ id taskId }}
                    tasks {{ __typename id }}
                    complete
                }}
                taskPlannedSessions(taskId: "{TASK_ID}", from: "2026-11-20T00:00:00Z") {{ sessions {{ id }} nextCursor }}
            }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["user"]["loggedTime"],
        serde_json::json!({
            "entries": [
                { "id": ENTRY_ID.to_string(), "taskId": TASK_ID.to_string() },
                { "id": Uuid::from_u128(0xe19).to_string(), "taskId": TASK_ID.to_string() },
            ],
            "tasks": [{ "__typename": "GraphqlSoupDocument", "id": TASK_ID.to_string() }],
            "complete": true,
        })
    );
    assert_eq!(
        data["user"]["taskPlannedSessions"],
        serde_json::json!({ "sessions": [{ "id": SESSION_ID.to_string() }], "nextCursor": null })
    );
}

#[tokio::test]
async fn planning_time_replies_with_the_session_and_its_task() {
    let harness = harness();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID)]);
    let planned = Uuid::from_u128(0x5e57);

    let response = execute_time_query(
        &harness,
        &format!(
            r#"mutation {{ planTime(input: {{
                id: "{planned}", taskId: "{TASK_ID}",
                startsAt: "2026-11-21T09:00:00Z", endsAt: "2026-11-21T10:30:00Z",
            }}) {{
                session {{ id startsAt endsAt task {{ id }} }}
                task {{ __typename id }}
            }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        serde_json::json!({ "planTime": {
            "session": {
                "id": planned.to_string(),
                "startsAt": "2026-11-21T09:00:00+00:00",
                "endsAt": "2026-11-21T10:30:00+00:00",
                "task": { "id": TASK_ID.to_string() },
            },
            "task": { "__typename": "GraphqlSoupDocument", "id": TASK_ID.to_string() },
        } })
    );
}

/// One task's 90 minutes, for every scope.
struct OneTaskSummary;

impl TimeReportService for OneTaskSummary {
    async fn summary(
        &self,
        _: &MacroUserIdStr<'static>,
        _: TimeScope,
        period: TimePeriod,
        _: TimeBreakdown,
    ) -> Result<TimeSummary, TimeTrackingError> {
        Ok(TimeSummary {
            from: period.from(),
            to: period.to(),
            total_minutes: 90,
            task_count: 1,
            scope_task_count: None,
            complete: true,
            groups: vec![TimeGroup {
                key: TimeGroupKey::Task {
                    task_id: TASK_ID.to_string(),
                },
                minutes: 90,
                task_count: 1,
                rows: Vec::new(),
            }],
            then_totals: Vec::new(),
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

#[tokio::test]
async fn the_viewers_time_summary_resolves_each_task_row_to_its_task() {
    let harness = harness();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(TASK_ID)]);
    let viewer = MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap();

    let response = harness
        .schema
        .execute(
            harness
                .request(
                    r#"{ user { timeSummary(input: {
                        scope: TEAM, from: "2026-11-23", to: "2026-11-29", groupBy: TASK
                    }) {
                        totalMinutes
                        groups { key { by taskId task { __typename id name } } minutes }
                    } } }"#,
                    authenticated_parts(),
                )
                .data(viewer)
                .data(TimeReportGraphqlContext::new(
                    Arc::new(OneTaskSummary),
                    Arc::new(EditsEveryTask),
                )),
        )
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["user"]["timeSummary"],
        serde_json::json!({
            "totalMinutes": 90,
            "groups": [{
                "key": {
                    "by": "TASK",
                    "taskId": TASK_ID.to_string(),
                    "task": {
                        "__typename": "GraphqlSoupDocument",
                        "id": TASK_ID.to_string(),
                        "name": format!("Document {TASK_ID}"),
                    },
                },
                "minutes": 90,
            }],
        })
    );
}
