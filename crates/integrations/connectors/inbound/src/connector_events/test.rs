use super::*;
use crate::ConnectorChange;
use crate::test_support::user;
use axum::body::Body;
use axum::http::Request;
use connector_core::model::{Account, AccountId, Connection, ConnectionId, ProviderId};
use connectors_core::models::{ConnectorId, ConnectorKey};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tower::ServiceExt as _;

const SECRET: &str = "events-secret";

/// Applies each event id once, and none older than the last applied to
/// its connection, answering `Connected`/`Removed` for the events that make
/// or end a connection.
#[derive(Default)]
struct FakeEvents {
    applied: Mutex<HashSet<String>>,
    sequences: Mutex<HashMap<String, u64>>,
    failing: bool,
}

#[async_trait::async_trait]
impl ServiceEvents for FakeEvents {
    async fn apply(
        &self,
        event_id: &str,
        sequence: u64,
        event: ServiceEvent,
    ) -> Result<EventEffect, rootcause::Report> {
        if self.failing {
            return Err(rootcause::report!("the table is down"));
        }
        if !self.applied.lock().unwrap().insert(event_id.to_owned()) {
            return Ok(EventEffect::Repeated);
        }
        let connection = match &event {
            ServiceEvent::Connected { connection_id, .. }
            | ServiceEvent::StatusChanged { connection_id, .. }
            | ServiceEvent::Disconnected { connection_id, .. } => connection_id.clone(),
        };
        let mut sequences = self.sequences.lock().unwrap();
        let last = sequences.entry(connection).or_default();
        if sequence <= *last {
            return Ok(EventEffect::Superseded);
        }
        *last = sequence;
        drop(sequences);
        let notion = ConnectorKey::App(ConnectorId::parse("notion").unwrap());
        Ok(match event {
            ServiceEvent::Connected { user, .. } => EventEffect::Connected { user, key: notion },
            ServiceEvent::Disconnected { user, .. } => EventEffect::Removed { user, key: notion },
            ServiceEvent::StatusChanged { .. } => EventEffect::Quiet,
        })
    }
}

type Log = Arc<Mutex<Vec<(&'static str, ConnectorChange)>>>;

fn hook(log: &Log, which: &'static str) -> ConnectorHook {
    let log = log.clone();
    Arc::new(move |change| {
        log.lock().unwrap().push((which, change));
        Box::pin(async {})
    })
}

fn router(events: FakeEvents, log: &Log) -> Router {
    connector_events_router(
        ConnectorEventsState::new(SECRET.to_owned(), Arc::new(events))
            .with_connected_hook(hook(log, "connected"))
            .with_removed_hook(hook(log, "removed")),
    )
}

fn connected() -> Event {
    Event::Connected(Connection {
        id: ConnectionId("conn".to_owned()),
        user: user("owner"),
        provider: ProviderId("notion-mcp".to_owned()),
        account: Account {
            id: AccountId("account".to_owned()),
            label: "owner@example.com".to_owned(),
        },
        scopes: Vec::new(),
        status: Status::Active,
    })
}

/// A delivery as the service signs it, `skew` seconds off now.
fn delivery(
    event_id: &str,
    sequence: u64,
    event: &Event,
    secret: &str,
    skew: i64,
) -> Request<Body> {
    signed(
        event_id,
        sequence,
        serde_json::to_vec(event).unwrap(),
        secret,
        skew,
    )
}

/// `body` delivered as the service signs a delivery.
fn signed(event_id: &str, sequence: u64, body: Vec<u8>, secret: &str, skew: i64) -> Request<Body> {
    let at = now().saturating_add_signed(skew);
    let signature = connector_client::events::sign_delivery(
        &Secret(secret.to_owned()),
        event_id,
        sequence,
        at,
        &body,
    )
    .unwrap();
    Request::post(EVENTS_PATH)
        .header(EVENT_ID_HEADER, event_id)
        .header(SEQUENCE_HEADER, sequence.to_string())
        .header(TIMESTAMP_HEADER, at.to_string())
        .header(SIGNATURE_HEADER, signature)
        .body(Body::from(body))
        .unwrap()
}

async fn send(router: &Router, request: Request<Body>) -> StatusCode {
    router.clone().oneshot(request).await.unwrap().status()
}

/// A signed `Connected` runs the connected hook; the same event delivered
/// again is accepted and runs nothing.
#[tokio::test]
async fn connected_twice_fires_once() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);

    let first = send(&router, delivery("event_1", 1, &connected(), SECRET, 0)).await;
    let again = send(&router, delivery("event_1", 1, &connected(), SECRET, 0)).await;

    assert_eq!(
        (first, again),
        (StatusCode::NO_CONTENT, StatusCode::NO_CONTENT)
    );
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].0, "connected");
    assert_eq!(log[0].1.user, user("owner"));
}

/// The last connection's `Disconnected` runs the removed hook.
#[tokio::test]
async fn disconnected_fires_removed() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);
    let event = Event::Disconnected {
        user: user("owner"),
        connection: ConnectionId("conn".to_owned()),
        revoke: Some(connector_core::model::RevokeOutcome::Revoked),
    };

    assert_eq!(
        send(&router, delivery("event_2", 2, &event, SECRET, 0)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(log.lock().unwrap()[0].0, "removed");
}

/// A wrong secret, a stale timestamp or no signature is refused, and
/// nothing is applied.
#[tokio::test]
async fn unsigned_or_stale_deliveries_are_refused() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);

    assert_eq!(
        send(&router, delivery("e", 1, &connected(), "wrong-secret", 0)).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&router, delivery("e", 1, &connected(), SECRET, -301)).await,
        StatusCode::UNAUTHORIZED
    );
    let unsigned = Request::post(EVENTS_PATH)
        .header(EVENT_ID_HEADER, "e")
        .body(Body::from(serde_json::to_vec(&connected()).unwrap()))
        .unwrap();
    assert_eq!(send(&router, unsigned).await, StatusCode::UNAUTHORIZED);
    assert!(log.lock().unwrap().is_empty());
}

/// A body over the limit is refused before its signature is read, signed
/// or not, even where the host lifts the default body limit (cognition
/// does, for uploads).
#[tokio::test]
async fn an_oversized_body_is_refused_before_verification() {
    let log = Log::default();
    let router = Router::new()
        .merge(router(FakeEvents::default(), &log))
        .layer(DefaultBodyLimit::disable());
    let oversized = vec![b' '; 65 * 1024];

    let signed_oversized = signed("e", 1, oversized.clone(), SECRET, 0);
    assert_eq!(
        send(&router, signed_oversized).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let unsigned = Request::post(EVENTS_PATH)
        .header(EVENT_ID_HEADER, "e")
        .body(Body::from(oversized))
        .unwrap();
    assert_eq!(
        send(&router, unsigned).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    // Just under the limit is read, and refused only as unsigned.
    let under = Request::post(EVENTS_PATH)
        .header(EVENT_ID_HEADER, "e")
        .body(Body::from(vec![b' '; MAX_EVENT_BYTES]))
        .unwrap();
    assert_eq!(send(&router, under).await, StatusCode::UNAUTHORIZED);
    assert!(log.lock().unwrap().is_empty());
}

/// A signed body that isn't an event is a bad request.
#[tokio::test]
async fn signed_garbage_is_a_bad_request() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);
    let request = signed("e", 1, b"{\"not\":\"an event\"}".to_vec(), SECRET, 0);
    assert_eq!(send(&router, request).await, StatusCode::BAD_REQUEST);
}

/// A failure to apply answers 500, so the service delivers it again.
#[tokio::test]
async fn failure_to_apply_is_retried() {
    let log = Log::default();
    let router = router(
        FakeEvents {
            failing: true,
            ..FakeEvents::default()
        },
        &log,
    );
    assert_eq!(
        send(&router, delivery("e", 1, &connected(), SECRET, 0)).await,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(log.lock().unwrap().is_empty());
}

/// The event id and sequence are signed: a delivery whose id or sequence
/// was changed, or that carries no sequence, is refused.
#[tokio::test]
async fn a_changed_id_or_sequence_is_refused() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);

    let mut renamed = delivery("event_1", 1, &connected(), SECRET, 0);
    renamed
        .headers_mut()
        .insert(EVENT_ID_HEADER, "event_2".parse().unwrap());
    let mut resequenced = delivery("event_1", 1, &connected(), SECRET, 0);
    resequenced
        .headers_mut()
        .insert(SEQUENCE_HEADER, "9".parse().unwrap());
    let mut unsequenced = delivery("event_1", 1, &connected(), SECRET, 0);
    unsequenced.headers_mut().remove(SEQUENCE_HEADER);

    for request in [renamed, resequenced, unsequenced] {
        assert_eq!(send(&router, request).await, StatusCode::UNAUTHORIZED);
    }
    assert!(log.lock().unwrap().is_empty());
}

/// A `Connected` delivered after its connection's `Disconnected`, with an
/// older sequence, is accepted and runs no hook.
#[tokio::test]
async fn an_older_event_is_accepted_and_runs_nothing() {
    let log = Log::default();
    let router = router(FakeEvents::default(), &log);
    let disconnected = Event::Disconnected {
        user: user("owner"),
        connection: ConnectionId("conn".to_owned()),
        revoke: Some(connector_core::model::RevokeOutcome::Revoked),
    };

    assert_eq!(
        send(&router, delivery("event_2", 2, &disconnected, SECRET, 0)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&router, delivery("event_1", 1, &connected(), SECRET, 0)).await,
        StatusCode::NO_CONTENT
    );
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].0, "removed");
}
