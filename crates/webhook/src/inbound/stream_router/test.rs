use super::{WebhookStreamRouterState, webhook_stream_router};
use crate::domain::models::{NormalizedWebhookEvent, WebhookFilters, WebhookScope};
use crate::domain::stream::{
    DeliveredEvent, StreamAudience, StreamCandidateEvent, StreamCursor, StreamItem,
    WebhookEventStreamService, WebhookStreamError,
};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use futures::stream::BoxStream;
use macro_authorization::{
    InternalIdentityClaims, MacroAuthorizationError, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const SUBSCRIBER_ID: &str = "macro|reader@example.com";

/// Records the cursor each open asked to resume after.
#[derive(Clone, Default)]
struct RecordingStreams {
    opened: Arc<Mutex<Vec<Option<StreamCursor>>>>,
}

impl WebhookEventStreamService for RecordingStreams {
    async fn open_stream(
        &self,
        _subscriber: MacroUserIdStr<'static>,
        _scope: WebhookScope,
        _filters: WebhookFilters,
        after: Option<StreamCursor>,
    ) -> Result<BoxStream<'static, StreamItem>, WebhookStreamError> {
        self.opened.lock().unwrap().push(after);
        Ok(Box::pin(futures::stream::empty()))
    }
}

/// Yields fixed items, then ends.
#[derive(Clone)]
struct FixedStream(Vec<StreamItem>);

impl WebhookEventStreamService for FixedStream {
    async fn open_stream(
        &self,
        _subscriber: MacroUserIdStr<'static>,
        _scope: WebhookScope,
        _filters: WebhookFilters,
        _after: Option<StreamCursor>,
    ) -> Result<BoxStream<'static, StreamItem>, WebhookStreamError> {
        Ok(Box::pin(futures::stream::iter(self.0.clone())))
    }
}

/// The stream advertises its heartbeat interval, and writes a heartbeat as
/// `event: heartbeat` with `{}` data and no id, so it never moves a client's
/// cursor and SDK listeners can parse it.
#[tokio::test]
async fn the_stream_advertises_and_encodes_heartbeats() {
    let event = NormalizedWebhookEvent {
        event_id: uuid::Uuid::now_v7().to_string(),
        schema_version: 1,
        event_name: "document.updated".to_string(),
        entity_type: "document".to_string(),
        entity_id: "doc".to_string(),
        ordering_key: "doc".to_string(),
        occurred_at: chrono::Utc::now(),
        broker_envelope: serde_json::json!({ "event_type": "document.updated" }),
    };
    let router = webhook_stream_router::<_, _, ()>(WebhookStreamRouterState::new(
        FixedStream(vec![
            StreamItem::Event(DeliveredEvent {
                candidate: Arc::new(StreamCandidateEvent {
                    event: event.clone(),
                    audience: StreamAudience::User {
                        user_id: SUBSCRIBER_ID.to_string(),
                    },
                    trace_context: None,
                }),
                traceparent: None,
            }),
            StreamItem::Heartbeat,
        ]),
        MacroAuthorizationState::new(Arc::new(SignedIn)),
    ));
    let filters = "%5B%7B%22events%22%3A%5B%22document.updated%22%5D%7D%5D";
    let request = Request::builder()
        .uri(format!("/events/stream?scope=user&filters={filters}"))
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("x-macro-stream-heartbeat").unwrap(),
        "20"
    );
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    let body = body
        .strip_prefix(": open\n\n")
        .expect("the stream opens with a comment");
    let (first, heartbeat) = body.split_once("\n\n").unwrap();
    assert!(first.contains(&format!("id: {}", event.event_id)), "{body}");
    assert_eq!(heartbeat, "event: heartbeat\ndata: {}\n\n");
}

/// A delivery with a `traceparent` (to an agent teammate) carries it beside
/// the envelope; any other is the envelope alone, exactly as persisted
/// webhooks deliver it.
#[tokio::test]
async fn a_traced_delivery_carries_its_traceparent_beside_the_envelope() {
    let traceparent = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
    let candidate = |traceparent: Option<&str>| {
        StreamItem::Event(DeliveredEvent {
            candidate: Arc::new(StreamCandidateEvent {
                event: NormalizedWebhookEvent {
                    event_id: uuid::Uuid::now_v7().to_string(),
                    schema_version: 1,
                    event_name: "message.posted".to_string(),
                    entity_type: "channel".to_string(),
                    entity_id: "channel".to_string(),
                    ordering_key: "channel".to_string(),
                    occurred_at: chrono::Utc::now(),
                    broker_envelope: serde_json::json!({
                        "event_type": "message.posted",
                        "metadata": { "message_id": "m1" },
                    }),
                },
                audience: StreamAudience::User {
                    user_id: SUBSCRIBER_ID.to_string(),
                },
                trace_context: None,
            }),
            traceparent: traceparent.map(str::to_string),
        })
    };
    let router = webhook_stream_router::<_, _, ()>(WebhookStreamRouterState::new(
        FixedStream(vec![candidate(Some(traceparent)), candidate(None)]),
        MacroAuthorizationState::new(Arc::new(SignedIn)),
    ));
    let filters = "%5B%7B%22events%22%3A%5B%22message.posted%22%5D%7D%5D";
    let request = Request::builder()
        .uri(format!("/events/stream?scope=user&filters={filters}"))
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    let data: Vec<serde_json::Value> = body
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .map(|data| serde_json::from_str(data).unwrap())
        .collect();
    assert_eq!(
        data,
        vec![
            serde_json::json!({
                "event_type": "message.posted",
                "metadata": { "message_id": "m1" },
                "traceparent": traceparent,
            }),
            serde_json::json!({
                "event_type": "message.posted",
                "metadata": { "message_id": "m1" },
            }),
        ]
    );
}

#[derive(Clone, Default)]
struct SignedIn;

impl MacroAuthorizationService for SignedIn {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt != "valid" {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(UserContext {
            user_id: SUBSCRIBER_ID.to_string(),
            ..UserContext::default()
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<macro_authorization::ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt)
            .await
            .map(macro_authorization::ValidatedCredential::session)
    }

    async fn authorize_bot(
        &self,
        _bot_token: &str,
        _bot_scope: macro_authorization::BotScope,
        _acting_user: Option<macro_authorization::BotActingUserClaims>,
    ) -> Result<macro_authorization::BotAuthentication, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Open the stream with `last_event_id` and report the status and the cursor
/// the service was asked to resume after.
async fn open_with(last_event_id: &str) -> (StatusCode, Option<StreamCursor>) {
    open(last_event_id, "&resume=true").await
}

async fn open(last_event_id: &str, extra_query: &str) -> (StatusCode, Option<StreamCursor>) {
    let streams = RecordingStreams::default();
    let router = webhook_stream_router::<_, _, ()>(WebhookStreamRouterState::new(
        streams.clone(),
        MacroAuthorizationState::new(Arc::new(SignedIn)),
    ));
    // `[{"events":["document.updated"]}]`, percent-encoded.
    let filters = "%5B%7B%22events%22%3A%5B%22document.updated%22%5D%7D%5D";
    let request = Request::builder()
        .uri(format!(
            "/events/stream?scope=user&filters={filters}{extra_query}"
        ))
        .header(header::AUTHORIZATION, "Bearer valid")
        .header("last-event-id", last_event_id)
        .body(Body::empty())
        .unwrap();
    let status = router.oneshot(request).await.unwrap().status();
    let opened = streams.opened.lock().unwrap().first().copied().flatten();
    (status, opened)
}

/// A `Last-Event-ID` the service cannot read is no cursor at all: the
/// stream opens live, as it did before resuming existed. A 400 would stop
/// a browser `EventSource` from ever reconnecting.
#[tokio::test]
async fn an_unreadable_last_event_id_opens_the_stream_without_a_cursor() {
    for unreadable in [
        "garbage",
        "not-a-uuid-at-all",
        &uuid::Uuid::new_v4().to_string(),
    ] {
        let (status, opened) = open_with(unreadable).await;
        assert_eq!(status, StatusCode::OK, "{unreadable}");
        assert_eq!(opened, None, "{unreadable}");
    }
}

/// Replay is opt-in: a client that does not ask to resume (a browser
/// `EventSource` reconnecting, an SDK listener) gets the live stream it
/// always got, whatever `Last-Event-ID` it sends.
#[tokio::test]
async fn only_a_client_that_asks_to_resume_gets_a_cursor() {
    let id = uuid::Uuid::now_v7().to_string();
    let cursor = StreamCursor::parse(&id).unwrap();

    assert_eq!(open(&id, "").await, (StatusCode::OK, None));
    assert_eq!(open(&id, "&resume=false").await, (StatusCode::OK, None));
    assert_eq!(
        open(&id, "&resume=true").await,
        (StatusCode::OK, Some(cursor))
    );
}

/// A `resume` this service cannot read is no request to resume: the
/// stream opens live rather than refusing the client.
#[tokio::test]
async fn an_unreadable_resume_opens_the_stream_live() {
    let id = uuid::Uuid::now_v7().to_string();

    assert_eq!(open(&id, "&resume=1").await, (StatusCode::OK, None));
    assert_eq!(open(&id, "&resume=yes").await, (StatusCode::OK, None));
}

/// A `POST` selects the same stream with its filters in the body, so their
/// ids stay out of the URL, and resumes the same way.
#[tokio::test]
async fn a_post_body_selects_the_stream_and_resumes() {
    let streams = RecordingStreams::default();
    let router = webhook_stream_router::<_, _, ()>(WebhookStreamRouterState::new(
        streams.clone(),
        MacroAuthorizationState::new(Arc::new(SignedIn)),
    ));
    let id = uuid::Uuid::now_v7().to_string();
    let request = Request::builder()
        .method("POST")
        .uri("/events/stream?resume=true")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .header("last-event-id", &id)
        .body(Body::from(
            serde_json::json!({"scope": "user", "filters": [{"events": ["document.updated"]}]})
                .to_string(),
        ))
        .unwrap();

    let status = router.oneshot(request).await.unwrap().status();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        *streams.opened.lock().unwrap(),
        vec![Some(StreamCursor::parse(&id).unwrap())]
    );
}

/// Never yields: a quiet stream with no events and no heartbeats yet.
#[derive(Clone)]
struct QuietStream;

impl WebhookEventStreamService for QuietStream {
    async fn open_stream(
        &self,
        _subscriber: MacroUserIdStr<'static>,
        _scope: WebhookScope,
        _filters: WebhookFilters,
        _after: Option<StreamCursor>,
    ) -> Result<BoxStream<'static, StreamItem>, WebhookStreamError> {
        Ok(Box::pin(futures::stream::pending()))
    }
}

/// A quiet stream still answers at once over a real socket: its headers and
/// a first body chunk are written before any event or heartbeat. Proxies
/// such as the gateway's load balancer forward the headers only with the
/// first body bytes, and macrod gives the headers ten seconds, so without
/// that chunk a connect fails whenever the next heartbeat is further away.
#[tokio::test]
async fn a_quiet_stream_answers_at_once() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let router = webhook_stream_router::<_, _, ()>(WebhookStreamRouterState::new(
        QuietStream,
        MacroAuthorizationState::new(Arc::new(SignedIn)),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    let filters = "%5B%7B%22events%22%3A%5B%22document.updated%22%5D%7D%5D";
    socket
        .write_all(
            format!(
                "GET /events/stream?scope=user&filters={filters} HTTP/1.1\r\n\
                 host: {address}\r\nauthorization: Bearer valid\r\n\
                 accept: text/event-stream\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();

    let mut received = Vec::new();
    let answered = tokio::time::timeout(std::time::Duration::from_secs(1), async {
        let mut buffer = [0u8; 1024];
        loop {
            let read = socket.read(&mut buffer).await.unwrap();
            assert_ne!(read, 0, "the stream closed");
            received.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&received);
            if let Some((head, body)) = text.split_once("\r\n\r\n")
                && head.starts_with("HTTP/1.1 200")
                && body.contains(": open\n\n")
            {
                return;
            }
        }
    })
    .await;

    assert!(
        answered.is_ok(),
        "no headers and first chunk within 1 s; got {:?}",
        String::from_utf8_lossy(&received)
    );
}
