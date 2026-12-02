use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt as _;
use macro_authorization::{
    InternalAuthConfig, MacroAuthorizationServiceImpl, NoBotAuthorizer, NoUserApiKeyAuthorizer,
    NoopMacroAuthJwtValidator,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use teammate_broadcast::domain::models::{BroadcastKind, MessageId, Source};
use tower::ServiceExt as _;

use super::*;
use crate::anthropic_gateway::brain::{BrainCaller, BrainLookup, StoppedBrains};

const INTERNAL_KEY: &str = "local-only";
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
    Arc::new(Broadcasts::new(PgBroadcastRepo::new(pool.clone())))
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

fn send_request(body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/internal/teammate-broadcasts")
        .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

/// A message as CI sends it from its file.
fn message(id: &str, kind: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "kind": kind,
        "text": text,
        "source": {
            "commit": "0123456789abcdef0123456789abcdef01234567",
            "pr": 12,
            "author": "ops",
        },
    })
}

/// The same, sent straight through the service.
fn new_broadcast(id: &str, kind: BroadcastKind, text: &str) -> NewBroadcast {
    NewBroadcast {
        id: MessageId::try_from(id.to_owned()).unwrap(),
        kind,
        text: text.to_owned(),
        targets: Default::default(),
        source: Source {
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            pr: None,
            author: "ops".to_owned(),
        },
    }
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
async fn ci_sends_a_message_once_through_the_internal_key(pool: PgPool) {
    seed(&pool).await;
    let router = staff(broadcasts(&pool));
    let stop = message("0001-incident", "stop", "Incident: stop now.");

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
        .oneshot(send_request(message("0002-empty", "notice", " ")))
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);

    let sent = router
        .clone()
        .oneshot(send_request(stop.clone()))
        .await
        .unwrap();
    assert_eq!(sent.status(), StatusCode::CREATED);
    let sent = json(sent).await;
    assert_eq!(sent["deliveries"], 1);
    assert_eq!(sent["broadcast"]["kind"], "stop");
    assert_eq!(sent["broadcast"]["source"]["pr"], 12);

    // A rerun of the workflow sends nothing new.
    let again = router.clone().oneshot(send_request(stop)).await.unwrap();
    assert_eq!(again.status(), StatusCode::OK);
    assert_eq!(
        json(again).await["broadcast"]["id"],
        sent["broadcast"]["id"]
    );

    // The same id saying something else is refused.
    let changed = router
        .clone()
        .oneshot(send_request(message(
            "0001-incident",
            "stop",
            "Something else.",
        )))
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::CONFLICT);

    let report = router
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/internal/teammate-broadcasts/{}",
                    sent["broadcast"]["id"].as_str().unwrap()
                ))
                .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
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
            new_broadcast(
                "0001-incident",
                BroadcastKind::Notice,
                "Read the incident note.",
            ),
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

    assert!(brains.authenticate("mak_sam").await.unwrap().is_some());
    broadcasts
        .send(new_broadcast("0001-pause", BroadcastKind::Stop, ""), None)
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
    let pulled = json(pulled).await;
    assert_eq!(pulled["broadcasts"][0]["kind"], "stop");
    assert_eq!(pulled["standing"]["kind"], "stop");

    broadcasts
        .send(
            new_broadcast("0002-resume", BroadcastKind::Resume, ""),
            None,
        )
        .await
        .unwrap();
    assert!(brains.authenticate("mak_sam").await.unwrap().is_some());
}
