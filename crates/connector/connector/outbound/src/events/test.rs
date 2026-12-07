#![expect(
    clippy::disallowed_methods,
    reason = "tests read the outbox's raw rows with runtime queries"
)]

//! The events contract on the outbox, and delivery to a local webhook
//! receiver: signatures, retries, per-connection order.

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use connector_core::model::{
    Account, AccountId, Connection, ConnectionId, Event, MacroUserId, ProviderId, Scope, Secret,
    Status,
};
use connector_core::ports::outbound::{Clock, Events};
use connector_testkit::{ManualClock, contracts};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use url::Url;

use super::{
    EVENT_ID_HEADER, PgEvents, SEQUENCE_HEADER, SIGNATURE_HEADER, TIMESTAMP_HEADER,
    WebhookDelivery, signature,
};
use crate::postgres::test::read_back;

const SECRET: &str = "whsec-test-3c9a71";
const START: u64 = 1_800_000_000;

fn user(email: &str) -> MacroUserId {
    MacroUserId::try_from_email(email).expect("a valid email")
}

fn connected(id: &str) -> Event {
    Event::Connected(Connection {
        id: ConnectionId(id.into()),
        user: user("hooks-alice@example.com"),
        provider: ProviderId("acme".into()),
        account: Account {
            id: AccountId("acct-1".into()),
            label: "Acme".into(),
        },
        scopes: vec![Scope("read".into())],
        status: Status::Active,
    })
}

fn status_changed(id: &str, status: Status) -> Event {
    Event::StatusChanged {
        user: user("hooks-alice@example.com"),
        connection: ConnectionId(id.into()),
        status,
    }
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn events_contract(pool_opts: PgPoolOptions, opts: PgConnectOptions) {
    let pool = pool_opts.connect_with(opts.clone()).await.expect("a pool");
    let events = PgEvents::new(pool, Arc::new(ManualClock::new(START)));
    let published = || {
        read_back(&opts, async |mut conn| {
            let bodies: Vec<String> =
                sqlx::query_scalar("SELECT body FROM event_outbox ORDER BY seq")
                    .fetch_all(&mut conn)
                    .await
                    .expect("read the outbox");
            bodies
                .iter()
                .map(|b| serde_json::from_str(b).expect("an event's JSON"))
                .collect()
        })
    };
    contracts::events(&events, &published).await;
}

/// What the receiver got.
#[derive(Clone, Debug)]
struct Received {
    headers: HeaderMap,
    body: Bytes,
}

/// A local stand-in for Macro's webhook endpoint that records each request
/// and answers with a status the test sets.
#[derive(Clone)]
struct Receiver {
    got: Arc<Mutex<Vec<Received>>>,
    status: Arc<AtomicU16>,
}

impl Receiver {
    async fn start() -> (Self, Url) {
        let receiver = Receiver {
            got: Arc::default(),
            status: Arc::new(AtomicU16::new(204)),
        };
        let app = Router::new()
            .route(
                "/internal/connector/events",
                post(
                    async |State(r): State<Receiver>, headers: HeaderMap, body: Bytes| {
                        r.got.lock().expect("lock").push(Received { headers, body });
                        StatusCode::from_u16(r.status.load(Ordering::SeqCst)).expect("a status")
                    },
                ),
            )
            .with_state(receiver.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("an address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        let url = Url::parse(&format!("http://{addr}/internal/connector/events")).expect("a URL");
        (receiver, url)
    }

    fn answer(&self, status: u16) {
        self.status.store(status, Ordering::SeqCst);
    }

    fn take(&self) -> Vec<Received> {
        std::mem::take(&mut *self.got.lock().expect("lock"))
    }
}

fn header<'a>(r: &'a Received, name: &str) -> &'a str {
    r.headers
        .get(name)
        .unwrap_or_else(|| panic!("no {name} header"))
        .to_str()
        .expect("an ASCII header")
}

fn event_of(r: &Received) -> Event {
    serde_json::from_slice(&r.body).expect("the body is an event's JSON")
}

struct Setup {
    events: PgEvents,
    delivery: WebhookDelivery,
    clock: Arc<ManualClock>,
    receiver: Receiver,
    pool: PgPool,
}

async fn setup(pool: PgPool) -> Setup {
    let clock = Arc::new(ManualClock::new(START));
    let (receiver, url) = Receiver::start().await;
    let as_clock: Arc<dyn Clock> = clock.clone();
    Setup {
        events: PgEvents::new(pool.clone(), as_clock.clone()),
        delivery: WebhookDelivery::new(pool.clone(), as_clock, url, Secret(SECRET.into()))
            .expect("a delivery"),
        clock,
        receiver,
        pool,
    }
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn a_delivery_is_signed_and_verifies(pool: PgPool) {
    let s = setup(pool).await;
    let event = connected("conn_hook_1");
    s.events.publish(event.clone()).await;
    let delivered = s.delivery.deliver_due(10).await.expect("deliver");
    assert_eq!(delivered, 1);

    let got = s.receiver.take();
    assert_eq!(got.len(), 1, "one POST per event");
    let r = &got[0];
    assert_eq!(event_of(r), event, "the body is the event's serde JSON");
    assert_eq!(header(r, "content-type"), "application/json");

    // Verify as Macro would, independently of `signature`.
    let timestamp = header(r, TIMESTAMP_HEADER);
    assert_eq!(timestamp, START.to_string());
    let event_id = header(r, EVENT_ID_HEADER);
    let sequence = header(r, SEQUENCE_HEADER);
    let sent = header(r, SIGNATURE_HEADER)
        .strip_prefix("v2=")
        .expect("a v2 signature");
    // The ID and sequence are signed: a replay under another doesn't verify.
    let mac_over = |key: &[u8], id: &str, seq: &str| {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("a key");
        mac.update(format!("{id}.{seq}.{timestamp}.").as_bytes());
        mac.update(&r.body);
        mac.verify_slice(&hex::decode(sent).expect("hex")).is_ok()
    };
    assert!(
        mac_over(SECRET.as_bytes(), event_id, sequence),
        "the signature verifies with the shared secret"
    );
    assert!(!mac_over(b"another-secret", event_id, sequence));
    assert!(!mac_over(SECRET.as_bytes(), "another-id", sequence));
    assert!(!mac_over(SECRET.as_bytes(), event_id, "999999"));
    assert_eq!(
        header(r, SIGNATURE_HEADER),
        signature(
            &Secret(SECRET.into()),
            event_id,
            sequence.parse().expect("a number"),
            START,
            &r.body
        )
        .expect("sign")
    );

    let (id, seq, delivered_at): (macro_uuid::Uuid, i64, Option<i64>) =
        sqlx::query_as("SELECT id, seq, delivered_at FROM event_outbox")
            .fetch_one(&s.pool)
            .await
            .expect("the outbox row");
    assert_eq!(event_id, id.to_string());
    assert_eq!(sequence, seq.to_string(), "the sequence is the row's");
    assert_eq!(
        delivered_at,
        Some(START as i64),
        "the row is marked delivered"
    );
    assert_eq!(
        s.delivery.deliver_due(10).await.expect("deliver"),
        0,
        "a delivered event isn't sent again"
    );
    assert!(s.receiver.take().is_empty());
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn a_failed_delivery_stays_in_the_outbox_and_retries(pool: PgPool) {
    let s = setup(pool).await;
    s.events
        .publish(status_changed("conn_hook_retry", Status::NeedsReauth))
        .await;
    s.receiver.answer(500);
    assert_eq!(s.delivery.deliver_due(10).await.expect("deliver"), 0);
    let first = s.receiver.take();
    assert_eq!(first.len(), 1, "the failed attempt reached the receiver");

    let (attempts, next, last_error, delivered_at): (i32, i64, Option<String>, Option<i64>) =
        sqlx::query_as(
            "SELECT attempts, next_attempt_at, last_error, delivered_at FROM event_outbox",
        )
        .fetch_one(&s.pool)
        .await
        .expect("the outbox row");
    assert_eq!(attempts, 1);
    assert_eq!(last_error.as_deref(), Some("status 500"));
    assert_eq!(delivered_at, None, "a failed event stays pending");
    assert_eq!(next, START as i64 + 30, "the first retry backs off 30s");

    s.receiver.answer(204);
    assert_eq!(
        s.delivery.deliver_due(10).await.expect("deliver"),
        0,
        "not retried before its backoff"
    );
    assert!(s.receiver.take().is_empty());

    s.clock.advance(30);
    assert_eq!(s.delivery.deliver_due(10).await.expect("deliver"), 1);
    let second = s.receiver.take();
    assert_eq!(second.len(), 1);
    assert_eq!(
        header(&second[0], EVENT_ID_HEADER),
        header(&first[0], EVENT_ID_HEADER),
        "a retry carries the same event ID"
    );
    assert_eq!(
        second[0].body, first[0].body,
        "a retry sends the same bytes"
    );
    assert_eq!(
        header(&second[0], TIMESTAMP_HEADER),
        (START + 30).to_string(),
        "a retry is signed at its own time"
    );
    let delivered_at: Option<i64> = sqlx::query_scalar("SELECT delivered_at FROM event_outbox")
        .fetch_one(&s.pool)
        .await
        .expect("the outbox row");
    assert_eq!(delivered_at, Some(START as i64 + 30));
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn an_unreachable_endpoint_is_retried_later(pool: PgPool) {
    let clock = Arc::new(ManualClock::new(START));
    // A port nothing listens on: bind one, then free it.
    let addr = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("an address");
    let url = Url::parse(&format!("http://{addr}/events")).expect("a URL");
    let events = PgEvents::new(pool.clone(), clock.clone());
    let delivery =
        WebhookDelivery::new(pool.clone(), clock, url, Secret(SECRET.into())).expect("delivery");
    events.publish(connected("conn_hook_down")).await;
    assert_eq!(delivery.deliver_due(10).await.expect("deliver"), 0);
    let (attempts, last_error): (i32, Option<String>) =
        sqlx::query_as("SELECT attempts, last_error FROM event_outbox")
            .fetch_one(&pool)
            .await
            .expect("the outbox row");
    assert_eq!((attempts, last_error.as_deref()), (1, Some("connect")));
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn one_connections_events_arrive_in_order(pool: PgPool) {
    let s = setup(pool).await;
    let a1 = connected("conn_order_a");
    let a2 = status_changed("conn_order_a", Status::NeedsReauth);
    let b1 = connected("conn_order_b");
    for e in [&a1, &a2, &b1] {
        s.events.publish(e.clone()).await;
    }

    // Everything fails: a2 waits behind a1, b1 goes on its own.
    s.receiver.answer(503);
    assert_eq!(s.delivery.deliver_due(10).await.expect("deliver"), 0);
    let tried: Vec<Event> = s.receiver.take().iter().map(event_of).collect();
    assert_eq!(tried.len(), 2, "a2 isn't sent while a1 is undelivered");
    assert!(tried.contains(&a1) && tried.contains(&b1));

    s.receiver.answer(204);
    s.clock.advance(30);
    assert_eq!(s.delivery.deliver_due(10).await.expect("deliver"), 2);
    let first = s.receiver.take();
    let sent: Vec<Event> = first.iter().map(event_of).collect();
    assert!(sent.contains(&a1) && sent.contains(&b1) && !sent.contains(&a2));

    assert_eq!(s.delivery.deliver_due(10).await.expect("deliver"), 1);
    let second = s.receiver.take();
    let sent: Vec<Event> = second.iter().map(event_of).collect();
    assert_eq!(sent, vec![a2.clone()], "a2 follows once a1 is delivered");

    // Its sequence is larger than a1's, so a receiver can drop a1 arriving late.
    let seq = |r: &Received| header(r, SEQUENCE_HEADER).parse::<u64>().expect("a number");
    let a1_seq = first
        .iter()
        .find(|r| event_of(r) == a1)
        .map(seq)
        .expect("a1 was sent");
    assert!(seq(&second[0]) > a1_seq);
}

#[sqlx::test(migrator = "crate::postgres::MIGRATOR")]
async fn delivery_gives_up_after_its_attempts(pool: PgPool) {
    let s = setup(pool).await;
    s.events.publish(connected("conn_hook_dead")).await;
    s.events
        .publish(status_changed("conn_hook_dead", Status::NeedsReauth))
        .await;
    s.receiver.answer(500);
    for _ in 0..super::delivery::MAX_ATTEMPTS {
        s.delivery.deliver_due(10).await.expect("deliver");
        s.clock.advance(3600);
    }
    let attempts: Vec<(i32, Option<i64>)> =
        sqlx::query_as("SELECT attempts, gave_up_at FROM event_outbox ORDER BY seq")
            .fetch_all(&s.pool)
            .await
            .expect("the outbox rows");
    assert_eq!(attempts[0].0, super::delivery::MAX_ATTEMPTS);
    assert!(attempts[0].1.is_some(), "the first event was given up on");
    assert_eq!(
        attempts[1].0, 0,
        "the second waited behind the first until then"
    );
    s.receiver.answer(204);
    s.receiver.take();
    assert_eq!(
        s.delivery.deliver_due(10).await.expect("deliver"),
        1,
        "once the first is given up on, the next one goes"
    );
}
