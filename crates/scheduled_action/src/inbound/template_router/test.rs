use axum::Router;
use entity_access::domain::models::AccessLevel;
use macro_authorization::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;
use serde_json::{Value, json};

use super::*;
use crate::domain::ports::ScheduledActionService;
use crate::domain::service::test::{USER, configuration, service};
use crate::domain::templates::test::templates_for;
use crate::inbound::axum_router::test::{FakeAuth, FakeEntityAccessService, OTHER, request};

fn other() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(OTHER.to_owned()).unwrap()
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(USER.to_owned()).unwrap()
}

/// A template router where `OTHER` shares a routine and `USER` activates
/// it, with sharing on for `viewers`. Both hold owner-level receipts, so the
/// domain alone tells whose routine is whose.
async fn app(viewers: &[MacroUserIdStr<'static>]) -> (Router, Uuid) {
    let actions = service(false);
    let source = actions
        .create_action(&CreationPrincipal::User(other()), configuration(false))
        .await
        .unwrap()
        .id
        .unwrap();
    let (templates, _) = templates_for(&actions, viewers);
    let router = routine_template_router::<_, _, _, ()>(RoutineTemplateRouterState {
        service: Arc::new(templates),
        access_service: Arc::new(FakeEntityAccessService::with([
            (USER, AccessLevel::Owner),
            (OTHER, AccessLevel::Owner),
        ])),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuth)),
    });
    (router, source)
}

fn share(description: &str) -> Value {
    json!({"description": description, "variables": []})
}

fn routine_update(name: &str) -> Value {
    json!({
        "name": name,
        "kind": "Agent",
        "trigger": {"type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC"},
        "task": {"model": "model", "prompt": "summarize", "user_prompt": "task"},
    })
}

#[tokio::test]
async fn an_activated_routine_is_offered_ignores_and_accepts_template_updates() {
    let (app, source) = app(&[owner(), other()]).await;
    let template = format!("/scheduled-actions/{source}/template");
    let (status, shared) = request(&app, "PUT", &template, "other", share("First")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shared["version"], 1);
    let (status, activated) = request(
        &app,
        "POST",
        &format!("{template}/activate"),
        "owner",
        serde_json::to_value(configuration(false)).unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let copy = activated["id"].as_str().unwrap().to_owned();
    let update = format!("/scheduled-actions/{copy}/template-update");

    let (status, body) = request(&app, "GET", &update, "owner", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"update": null}));

    request(&app, "PUT", &template, "other", share("Second")).await;
    let (status, body) = request(&app, "GET", &update, "owner", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["update"]["template"]["version"], 2);
    assert_eq!(body["update"]["template"]["description"], "Second");
    assert_eq!(body["update"]["accepted_version"], 1);
    assert_eq!(body["update"]["ignored_version"], Value::Null);
    assert_eq!(body["update"]["previous"]["version"], 1);
    assert_eq!(body["update"]["previous"]["description"], "First");

    let (status, body) = request(
        &app,
        "POST",
        &format!("{update}/ignore"),
        "owner",
        json!({"version": 3}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, _) = request(
        &app,
        "POST",
        &format!("{update}/ignore"),
        "owner",
        json!({"version": 2}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = request(&app, "GET", &update, "owner", Value::Null).await;
    assert_eq!(body, json!({"update": null}));

    request(&app, "PUT", &template, "other", share("Third")).await;
    let (_, body) = request(&app, "GET", &update, "owner", Value::Null).await;
    assert_eq!(body["update"]["template"]["version"], 3);
    assert_eq!(body["update"]["ignored_version"], 2);

    let (status, accepted) = request(
        &app,
        "POST",
        &format!("{update}/accept"),
        "owner",
        json!({"version": 3, "routine": routine_update("Taken update")}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    assert_eq!(accepted["id"], copy.as_str());
    assert_eq!(accepted["name"], "Taken update");
    assert_eq!(accepted["template_id"], source.to_string());
    assert_eq!(
        accepted["schedule"], "0 0 9 * * *",
        "the update route's response"
    );
    let (_, body) = request(&app, "GET", &update, "owner", Value::Null).await;
    assert_eq!(body, json!({"update": null}));
}

#[tokio::test]
async fn template_updates_are_the_routines_owners_alone() {
    let (app, source) = app(&[owner(), other()]).await;
    let template = format!("/scheduled-actions/{source}/template");
    request(&app, "PUT", &template, "other", share("First")).await;
    let (_, activated) = request(
        &app,
        "POST",
        &format!("{template}/activate"),
        "owner",
        serde_json::to_value(configuration(false)).unwrap(),
    )
    .await;
    request(&app, "PUT", &template, "other", share("Second")).await;
    let update = format!(
        "/scheduled-actions/{}/template-update",
        activated["id"].as_str().unwrap()
    );

    // The template's author holds an owner-level receipt but isn't the owner.
    for (method, uri, body) in [
        ("GET", update.clone(), Value::Null),
        ("POST", format!("{update}/ignore"), json!({"version": 2})),
        (
            "POST",
            format!("{update}/accept"),
            json!({"version": 2, "routine": routine_update("Mine now")}),
        ),
    ] {
        let (status, _) = request(&app, method, &uri, "other", body.clone()).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
        let (status, _) = request(&app, method, &uri, "stranger", body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[tokio::test]
async fn template_updates_answer_not_found_without_the_flag() {
    let (app, source) = app(&[other()]).await;
    let routine = format!("/scheduled-actions/{source}/template-update");
    for (method, uri, body) in [
        ("GET", routine.clone(), Value::Null),
        ("POST", format!("{routine}/ignore"), json!({"version": 1})),
        (
            "POST",
            format!("{routine}/accept"),
            json!({"version": 1, "routine": routine_update("x")}),
        ),
    ] {
        let (status, _) = request(&app, method, &uri, "owner", body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

#[tokio::test]
async fn a_routine_not_activated_from_a_template_has_no_update() {
    let (app, source) = app(&[owner(), other()]).await;
    let (status, body) = request(
        &app,
        "GET",
        &format!("/scheduled-actions/{source}/template-update"),
        "other",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"update": null}));
    let (status, _) = request(
        &app,
        "POST",
        &format!("/scheduled-actions/{source}/template-update/ignore"),
        "other",
        json!({"version": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
