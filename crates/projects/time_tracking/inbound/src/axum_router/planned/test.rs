use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, header},
};
use chrono::TimeDelta;
use http_body_util::BodyExt;
use macro_authorization_inbound::MacroAuthorizationState;
use serde_json::{Value, json};
use tower::ServiceExt;

use super::super::time_tracking_router;
use super::*;
use crate::test_support::BearerIsUser;
use time_tracking_core::service::TimeTrackingServiceImpl;
use time_tracking_core::test_support::{
    AUTHOR, EDITOR, FakeAccess, FakeRepo, FixedRollout, OUTSIDER, RecordingPublisher,
    RecordingUpdates, TASK, TestClock, VIEWER, noon,
};

type Service =
    TimeTrackingServiceImpl<FakeRepo, FakeAccess, RecordingPublisher, RecordingUpdates, TestClock>;

struct App {
    router: Router,
    clock: TestClock,
}

fn app() -> App {
    let access = Arc::new(FakeAccess::team());
    let clock = TestClock::at(noon());
    let service: Service = TimeTrackingServiceImpl::new(
        FakeRepo::with_live_tasks(&[TASK]),
        access.clone(),
        Arc::new(FixedRollout(true)),
        RecordingPublisher::default(),
        RecordingUpdates::default(),
    )
    .with_clock(clock.clone());
    let router = time_tracking_router(TimeTrackingRouterState::new(
        Arc::new(service),
        access,
        MacroAuthorizationState::new(Arc::new(BearerIsUser)),
    ));
    App { router, clock }
}

async fn send(
    app: &App,
    user_id: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {user_id}"));
    let request = match body {
        Some(body) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => builder.body(Body::empty()),
    }
    .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, json)
}

fn planned_path() -> String {
    format!("/tasks/{TASK}/planned")
}

const SESSION: &str = "0193a1b2-0000-7000-8000-000000000001";

async fn plan(app: &App, user_id: &str, starts_at: &str, ends_at: &str) -> (StatusCode, Value) {
    send(
        app,
        user_id,
        "POST",
        &planned_path(),
        Some(json!({"id": SESSION, "startsAt": starts_at, "endsAt": ends_at})),
    )
    .await
}

#[tokio::test]
async fn an_editor_plans_time_and_reads_it_back_but_a_viewer_cannot_plan() {
    let app = app();

    let (planned, session) =
        plan(&app, EDITOR, "2026-11-21T09:00:30Z", "2026-11-21T10:30:00Z").await;
    let (refused, refusal) = send(
        &app,
        VIEWER,
        "POST",
        &planned_path(),
        Some(json!({"startsAt": "2026-11-21T09:00:00Z", "endsAt": "2026-11-21T10:00:00Z"})),
    )
    .await;
    let (listed, page) = send(&app, EDITOR, "GET", &planned_path(), None).await;
    let (read, by_id) = send(&app, EDITOR, "GET", &format!("/planned/{SESSION}"), None).await;

    assert_eq!(planned, StatusCode::OK);
    assert_eq!(session["id"], SESSION);
    assert_eq!(session["taskId"], TASK);
    assert_eq!(session["userId"], EDITOR);
    assert_eq!(session["startsAt"], "2026-11-21T09:00:00Z");
    assert_eq!(session["endsAt"], "2026-11-21T10:30:00Z");
    assert_eq!(session["minutes"], 90);
    assert_eq!(refused, StatusCode::FORBIDDEN);
    assert_eq!(refusal["code"], "forbidden");
    assert_eq!(listed, StatusCode::OK);
    assert_eq!(page["sessions"], json!([session.clone()]));
    assert_eq!(page["nextCursor"], Value::Null);
    assert_eq!(read, StatusCode::OK);
    assert_eq!(by_id, session);
}

#[tokio::test]
async fn another_persons_session_answers_not_found() {
    let app = app();
    plan(&app, EDITOR, "2026-11-21T09:00:00Z", "2026-11-21T10:00:00Z").await;
    let path = format!("/planned/{SESSION}");

    let (read, body) = send(&app, AUTHOR, "GET", &path, None).await;
    let (moved, _) = send(
        &app,
        AUTHOR,
        "PATCH",
        &path,
        Some(json!({"startsAt": "2026-11-21T11:00:00Z", "endsAt": "2026-11-21T12:00:00Z"})),
    )
    .await;
    let (removed, _) = send(&app, AUTHOR, "DELETE", &path, None).await;
    let (listed, page) = send(&app, AUTHOR, "GET", &planned_path(), None).await;

    assert_eq!(read, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
    assert_eq!(moved, StatusCode::NOT_FOUND);
    assert_eq!(removed, StatusCode::NOT_FOUND);
    assert_eq!(listed, StatusCode::OK);
    assert_eq!(page["sessions"], json!([]));
}

#[tokio::test]
async fn someone_without_access_to_the_task_cannot_list_its_sessions() {
    let app = app();

    let (status, body) = send(&app, OUTSIDER, "GET", &planned_path(), None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
}

#[tokio::test]
async fn a_session_moves_and_is_removed() {
    let app = app();
    plan(&app, EDITOR, "2026-11-21T09:00:00Z", "2026-11-21T10:00:00Z").await;
    let path = format!("/planned/{SESSION}");

    let (moved, session) = send(
        &app,
        EDITOR,
        "PATCH",
        &path,
        Some(json!({"startsAt": "2026-11-21T13:00:00Z", "endsAt": "2026-11-21T13:15:00Z"})),
    )
    .await;
    let (removed, body) = send(&app, EDITOR, "DELETE", &path, None).await;
    let (gone, _) = send(&app, EDITOR, "GET", &path, None).await;

    assert_eq!(moved, StatusCode::OK);
    assert_eq!(session["startsAt"], "2026-11-21T13:00:00Z");
    assert_eq!(session["minutes"], 15);
    assert_eq!(removed, StatusCode::NO_CONTENT);
    assert_eq!(body, Value::Null);
    assert_eq!(gone, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_session_too_long_is_a_bad_request() {
    let app = app();

    let (status, body) = plan(&app, EDITOR, "2026-11-21T09:00:00Z", "2026-11-22T09:01:00Z").await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_input");
}

#[tokio::test]
async fn the_week_lists_the_callers_overlapping_sessions() {
    let app = app();
    plan(&app, EDITOR, "2026-11-21T09:00:00Z", "2026-11-21T10:00:00Z").await;

    let (status, body) = send(
        &app,
        EDITOR,
        "GET",
        "/planned?from=2026-11-16T00:00:00Z&to=2026-11-23T00:00:00Z",
        None,
    )
    .await;
    let (other_week, empty) = send(
        &app,
        EDITOR,
        "GET",
        "/planned?from=2026-11-23T00:00:00Z&to=2026-11-30T00:00:00Z",
        None,
    )
    .await;
    let (too_long, refusal) = send(
        &app,
        EDITOR,
        "GET",
        "/planned?from=2026-01-01T00:00:00Z&to=2026-06-01T00:00:00Z",
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["complete"], true);
    assert_eq!(body["sessions"][0]["id"], SESSION);
    assert_eq!(other_week, StatusCode::OK);
    assert_eq!(empty["sessions"], json!([]));
    assert_eq!(too_long, StatusCode::BAD_REQUEST);
    assert_eq!(refusal["code"], "invalid_input");
}

#[tokio::test]
async fn a_started_session_is_logged_once_in_the_callers_zone() {
    let app = app();
    plan(&app, EDITOR, "2026-11-21T03:00:00Z", "2026-11-21T04:00:00Z").await;
    let path = format!("/planned/{SESSION}/log");

    let (early, refusal) = send(&app, EDITOR, "POST", &path, Some(json!({}))).await;
    app.clock.advance(TimeDelta::days(1));
    let request = json!({"timeZone": "America/New_York", "note": "drafting"});
    let (logged, body) = send(&app, EDITOR, "POST", &path, Some(request.clone())).await;
    let (again, replay) = send(&app, EDITOR, "POST", &path, Some(request)).await;
    let (gone, _) = send(&app, EDITOR, "GET", &format!("/planned/{SESSION}"), None).await;

    assert_eq!(early, StatusCode::BAD_REQUEST);
    assert_eq!(refusal["code"], "invalid_input");
    assert_eq!(logged, StatusCode::OK);
    assert_eq!(body["entry"]["id"], SESSION);
    assert_eq!(body["entry"]["date"], "2026-11-20");
    assert_eq!(body["entry"]["minutes"], 60);
    assert_eq!(body["entry"]["startedAt"], "2026-11-21T03:00:00Z");
    assert_eq!(body["entry"]["note"], "drafting");
    assert_eq!(body["totalMinutes"], 60);
    assert_eq!(again, StatusCode::OK);
    assert_eq!(replay, body);
    assert_eq!(gone, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unknown_zone_is_a_bad_request() {
    let app = app();
    plan(&app, EDITOR, "2026-11-20T09:00:00Z", "2026-11-20T10:00:00Z").await;

    let (status, body) = send(
        &app,
        EDITOR,
        "POST",
        &format!("/planned/{SESSION}/log"),
        Some(json!({"timeZone": "Mars/Olympus"})),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_input");
}
