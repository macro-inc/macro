use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt as _;
use macro_authorization::{
    InternalAuthConfig, MacroAuthorizationServiceImpl, NoBotAuthorizer, NoUserApiKeyAuthorizer,
    NoopMacroAuthJwtValidator,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use teammate_broadcast::domain::models::Senders;
use tower::ServiceExt as _;

use super::*;
use crate::anthropic_gateway::brain::{BrainCaller, BrainLookup, StoppedBrains};

const INTERNAL_KEY: &str = "local-only";
const SENDER: &str = "macro|ops@macro.com";
const AGENT: &str = "macro|sam@agents.macro.invalid";

/// Sam, a teammate on a computer of its own.
async fn seed(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('01900000-0000-7000-8000-00000000000c', 'sam', 'sam@agents.macro.invalid', 'cus_sam');
        INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES
            ('macro|sam@agents.macro.invalid', 'sam@agents.macro.invalid',
                '01900000-0000-7000-8000-00000000000c', TRUE);
        INSERT INTO hosted_runtime_host (id, name, awake_capacity_units, sold_capacity_units)
        VALUES ('00000000-0000-7000-8000-00000000b0b0', 'host', 9, 9);
        INSERT INTO hosted_runtime
            (id, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry, state,
             created_by, price_id, purchase_key, host_id, agent_user_id)
        VALUES
            ('00000000-0000-7000-8000-0000000000c1', '00000000-0000-7000-8000-0000000000aa',
                'Sam', 'standard', 4, 8, 100, 'standard@2026-11', '{}', 'macro|owner@example.com',
                'price_standard', 'buy-1', '00000000-0000-7000-8000-00000000b0b0',
                'macro|sam@agents.macro.invalid');
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Any key is Sam's.
struct Sam;

impl BrainAuthenticator for Sam {
    fn authenticate<'a>(&'a self, _key: &'a str) -> BrainLookup<'a> {
        Box::pin(async {
            Ok(Some(BrainCaller {
                user_id: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
                team_id: Uuid::nil(),
            }))
        })
    }
}

fn broadcasts(pool: &PgPool) -> Arc<PgBroadcasts> {
    Arc::new(Broadcasts::new(
        PgBroadcastRepo::new(pool.clone()),
        Senders::parse(SENDER).unwrap(),
    ))
}

fn staff(broadcasts: Arc<PgBroadcasts>) -> Router {
    let auth = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: INTERNAL_KEY.to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    staff_router(broadcasts, MacroAuthorizationState::new(Arc::new(auth)))
}

fn teammate(broadcasts: Arc<PgBroadcasts>, sent: Arc<Notify>) -> Router {
    teammate_router(TeammateBroadcasts::new(
        Arc::new(Sam),
        BrainRollout::always_on(),
        broadcasts,
        sent,
        CancellationToken::new(),
    ))
}

fn send_request(acting_for: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/internal/teammate-broadcasts")
        .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
        .header(
            macro_authorization::INTERNAL_MACRO_USER_ID_HEADER,
            acting_for,
        )
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn brain_request(path: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", "Bearer mak_sam")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn json(response: Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_configured_sender_through_the_internal_key_sends(pool: PgPool) {
    seed(&pool).await;
    let router = staff(broadcasts(&pool));
    let stop = serde_json::json!({ "kind": "stop", "text": "Incident: stop now." });

    let other = router
        .clone()
        .oneshot(send_request("macro|other@macro.com", stop.clone()))
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::FORBIDDEN);

    let no_key = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internal/teammate-broadcasts")
                .header("content-type", "application/json")
                .body(Body::from(stop.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(no_key.status(), StatusCode::UNAUTHORIZED);

    let invalid = router
        .clone()
        .oneshot(send_request(
            SENDER,
            serde_json::json!({ "kind": "notice" }),
        ))
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

    let sent = router
        .clone()
        .oneshot(send_request(SENDER, stop))
        .await
        .unwrap();
    assert_eq!(sent.status(), StatusCode::CREATED);
    let sent = json(sent).await;
    assert_eq!(sent["matched"], 1);
    assert_eq!(sent["broadcast"]["kind"], "stop");

    let report = router
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/internal/teammate-broadcasts/{}",
                    sent["broadcast"]["id"].as_str().unwrap()
                ))
                .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
                .header(macro_authorization::INTERNAL_MACRO_USER_ID_HEADER, SENDER)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(report.status(), StatusCode::OK);
    let report = json(report).await;
    assert_eq!(
        (report["matched"].as_u64(), report["acked"].as_u64()),
        (Some(1), Some(0))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_waiting_pull_gets_a_broadcast_sent_while_it_waits_and_acks_it(pool: PgPool) {
    seed(&pool).await;
    let broadcasts = broadcasts(&pool);
    let sent = Arc::new(Notify::new());
    let shutdown = CancellationToken::new();
    tokio::spawn(listen(pool.clone(), Arc::clone(&sent), shutdown.clone()));
    let router = teammate(Arc::clone(&broadcasts), sent);

    let empty = router
        .clone()
        .oneshot(brain_request(
            "/brain/broadcasts/pull",
            serde_json::json!({ "wait_ms": 0 }),
        ))
        .await
        .unwrap();
    assert_eq!(json(empty).await["broadcasts"], serde_json::json!([]));

    // A long wait ends as soon as the broadcast is sent, not at its bound.
    let waiting = tokio::spawn(router.clone().oneshot(brain_request(
        "/brain/broadcasts/pull",
        serde_json::json!({ "wait_ms": 25000 }),
    )));
    // The listener may connect after the send; the pull then finds it when
    // its wait ends. Either way it is delivered.
    let notice = broadcasts
        .send(
            &MacroUserIdStr::try_from(SENDER.to_owned()).unwrap(),
            NewBroadcast {
                kind: teammate_broadcast::domain::models::BroadcastKind::Notice,
                text: "Read the incident note.".to_owned(),
                targets: Default::default(),
            },
            None,
        )
        .await
        .unwrap();
    let pulled = json(waiting.await.unwrap().unwrap()).await;
    assert_eq!(
        pulled["broadcasts"][0]["id"],
        notice.broadcast.id.to_string()
    );
    assert_eq!(pulled["broadcasts"][0]["kind"], "notice");
    assert_eq!(pulled["broadcasts"][0]["text"], "Read the incident note.");

    let acked = router
        .clone()
        .oneshot(brain_request(
            "/brain/broadcasts/ack",
            serde_json::json!({ "ids": [notice.broadcast.id] }),
        ))
        .await
        .unwrap();
    assert_eq!(acked.status(), StatusCode::NO_CONTENT);
    let after = router
        .oneshot(brain_request(
            "/brain/broadcasts/pull",
            serde_json::json!({ "wait_ms": 0 }),
        ))
        .await
        .unwrap();
    assert_eq!(json(after).await["broadcasts"], serde_json::json!([]));
    shutdown.cancel();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stopped_teammates_brain_is_refused_until_resumed(pool: PgPool) {
    seed(&pool).await;
    let broadcasts = broadcasts(&pool);
    let brains = StoppedBrains::new(Arc::new(Sam), broadcasts.clone());
    let sender = MacroUserIdStr::try_from(SENDER.to_owned()).unwrap();
    let send = |kind| NewBroadcast {
        kind,
        text: String::new(),
        targets: Default::default(),
    };

    assert!(brains.authenticate("mak_sam").await.unwrap().is_some());
    broadcasts
        .send(
            &sender,
            send(teammate_broadcast::domain::models::BroadcastKind::Stop),
            None,
        )
        .await
        .unwrap();
    assert!(matches!(
        brains.authenticate("mak_sam").await,
        Err(BrainLookupError::Stopped)
    ));

    // The broadcast routes still serve it: it reads the stop.
    let pulled = teammate(Arc::clone(&broadcasts), Arc::new(Notify::new()))
        .oneshot(brain_request(
            "/brain/broadcasts/pull",
            serde_json::json!({ "wait_ms": 0 }),
        ))
        .await
        .unwrap();
    assert_eq!(json(pulled).await["broadcasts"][0]["kind"], "stop");

    broadcasts
        .send(
            &sender,
            send(teammate_broadcast::domain::models::BroadcastKind::Resume),
            None,
        )
        .await
        .unwrap();
    assert!(brains.authenticate("mak_sam").await.unwrap().is_some());
}
