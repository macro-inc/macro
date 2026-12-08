use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, State},
    http::StatusCode,
    routing::post,
};
use connection_gateway_models::UniqueMessage;
use entity_kind::EntityType;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::{propagation::TraceContextPropagator, trace::SdkTracerProvider};
use serde_json::json;
use tracing::{Instrument as _, instrument::WithSubscriber as _};
use tracing_subscriber::layer::SubscriberExt as _;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::ConnectionGatewayClient;

const USER: &str = "macro|a/b#c?d%e@example.com";
const ENCODED_USER: &str = "macro%7Ca%2Fb%23c%3Fd%25e%40example.com";

#[test]
fn rejects_invalid_http_base_urls_at_construction() {
    for url in [
        "not-a-url",
        "ftp://example.test/gateway",
        "https://example.test/gateway?query=value",
        "https://example.test/gateway#fragment",
    ] {
        let error =
            ConnectionGatewayClient::try_new("test-key".to_owned(), url.to_owned()).unwrap_err();
        assert!(!format!("{error:?}").contains(url));
    }
}

#[tokio::test]
async fn sends_encoded_paths_and_propagates_trace_context_on_all_routes() {
    let server = MockServer::start().await;
    let client = ConnectionGatewayClient::new(
        "test-key".to_owned(),
        format!("{}/connection-gateway/", server.uri()),
    );
    let receipts = json!({
        "receipts": [{"user_id": USER, "delivery_count": 1, "active": true}],
    });

    Mock::given(method("POST"))
        .and(path("/connection-gateway/message/broadcast"))
        .respond_with(ResponseTemplate::new(202))
        .with_priority(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(receipts))
        .expect(3)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json([USER]))
        .expect(1)
        .mount(&server)
        .await;

    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
    let provider = SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    let trace_id = async {
        let span = tracing::info_span!("gateway_test");
        async {
            let trace_id = macro_tower_layers::current_trace_id().unwrap();
            let receipts = client
                .send_message(
                    EntityType::User.with_entity_str(USER),
                    "test".to_owned(),
                    json!({"hello": "world"}),
                )
                .await
                .unwrap();
            assert_eq!(receipts.len(), 1);
            assert_eq!(receipts[0].user_id, USER);
            assert_eq!(receipts[0].delivery_count, 1);
            assert!(receipts[0].active);

            client
                .batch_send_to_entities(
                    "test",
                    &json!({"hello": "world"}),
                    vec![EntityType::User.with_entity_str(USER)],
                )
                .await
                .unwrap();
            client
                .batch_send_unique_messages(vec![UniqueMessage {
                    message_type: "test".to_owned(),
                    message_content: json!({"hello": "world"}),
                    entity: EntityType::User.with_entity_string(USER.to_owned()),
                }])
                .await
                .unwrap();
            client
                .broadcast_message("test".to_owned(), json!({"hello": "world"}))
                .await
                .unwrap();
            assert_eq!(
                client
                    .track_entity_users(EntityType::User.with_entity_str(USER))
                    .await
                    .unwrap(),
                [USER]
            );
            trace_id
        }
        .instrument(span)
        .await
    }
    .with_subscriber(subscriber)
    .await;

    let requests = server.received_requests().await.unwrap();
    let paths: Vec<_> = requests.iter().map(|request| request.url.path()).collect();
    assert_eq!(
        paths,
        [
            &format!("/connection-gateway/message/send/user/{ENCODED_USER}"),
            "/connection-gateway/message/batch_send",
            "/connection-gateway/message/batch_send_unique",
            "/connection-gateway/message/broadcast",
            &format!("/connection-gateway/track/user/{ENCODED_USER}"),
        ]
    );
    for request in requests {
        assert_eq!(request.headers["x-internal-auth-key"], "test-key");
        let traceparent = request.headers["traceparent"].to_str().unwrap();
        assert!(traceparent.starts_with(&format!("00-{trace_id}-")));
        assert!(request.url.query().is_none());
    }
}

#[tokio::test]
async fn all_routes_report_http_status_even_when_the_error_body_has_the_success_shape() {
    let server = MockServer::start().await;
    let client = ConnectionGatewayClient::new("test-key".to_owned(), server.uri());

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_json(json!({"receipts": []})))
        .expect(4)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500).set_body_json([USER]))
        .expect(1)
        .mount(&server)
        .await;

    let errors = [
        client
            .send_message(
                EntityType::User.with_entity_str(USER),
                "test".to_owned(),
                json!(null),
            )
            .await
            .unwrap_err(),
        client
            .batch_send_message(
                "test".to_owned(),
                json!(null),
                vec![EntityType::User.with_entity_str(USER)],
            )
            .await
            .unwrap_err(),
        client
            .batch_send_unique_messages(vec![UniqueMessage {
                message_type: "test".to_owned(),
                message_content: json!(null),
                entity: EntityType::User.with_entity_string(USER.to_owned()),
            }])
            .await
            .unwrap_err(),
        client
            .broadcast_message("test".to_owned(), json!(null))
            .await
            .unwrap_err(),
        client
            .track_entity_users(EntityType::User.with_entity_str(USER))
            .await
            .unwrap_err(),
    ];

    for error in errors {
        let error = error.downcast::<reqwest::Error>().unwrap();
        assert_eq!(error.status(), Some(StatusCode::INTERNAL_SERVER_ERROR));
        assert!(error.url().is_none());
        assert!(!format!("{error:?}").contains("example.com"));
    }
}

#[tokio::test]
async fn rejects_a_final_redirect_response_without_exposing_the_url() {
    let server = MockServer::start().await;
    let client = ConnectionGatewayClient::new("test-key".to_owned(), server.uri());
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(300).set_body_json(json!({"receipts": []})))
        .expect(1)
        .mount(&server)
        .await;

    let error = client
        .send_message(
            EntityType::User.with_entity_str(USER),
            "test".to_owned(),
            json!(null),
        )
        .await
        .unwrap_err();
    let error = format!("{error:?}");
    assert!(error.contains("300 Multiple Choices"));
    assert!(!error.contains("example.com"));
    assert!(!error.contains(&server.uri()));
}

#[tokio::test]
async fn redacts_the_url_on_response_decode_errors() {
    let server = MockServer::start().await;
    let client = ConnectionGatewayClient::new("test-key".to_owned(), server.uri());
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("invalid json"))
        .expect(1)
        .mount(&server)
        .await;

    let error = client
        .track_entity_users(EntityType::User.with_entity_str(USER))
        .await
        .unwrap_err()
        .downcast::<reqwest::Error>()
        .unwrap();
    assert!(error.is_decode());
    assert!(error.url().is_none());
}

#[tokio::test]
async fn empty_batches_skip_serialization_and_network() {
    let server = MockServer::start().await;
    let client = ConnectionGatewayClient::new("test-key".to_owned(), server.uri());
    let unencodable = BTreeMap::from([(vec![1], true)]);

    assert!(
        client
            .batch_send_message("test".to_owned(), json!(null), vec![])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        client
            .batch_send_to_entities("test", &unencodable, vec![])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        client
            .batch_send_unique_messages(vec![])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn draining_error_bodies_keeps_the_connection_reusable() {
    let peers = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route(
            "/message/broadcast",
            post(
                |State(peers): State<Arc<Mutex<Vec<SocketAddr>>>>,
                 ConnectInfo(peer): ConnectInfo<SocketAddr>| async move {
                    peers.lock().unwrap().push(peer);

                    // Exceed the socket buffers so the entire response cannot be
                    // queued before the client reads the status and starts draining.
                    let chunk = Bytes::from(vec![b'x'; 64 * 1024]);
                    let chunks =
                        (0..128).map(move |_| Ok::<_, std::convert::Infallible>(chunk.clone()));
                    let body = Body::from_stream(futures::stream::iter(chunks));
                    (StatusCode::BAD_GATEWAY, body)
                },
            ),
        )
        .with_state(peers.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = ConnectionGatewayClient::new(
        "test-key".to_owned(),
        format!("http://{}", listener.local_addr().unwrap()),
    );
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    for _ in 0..2 {
        let error = client
            .broadcast_message("test".to_owned(), json!(null))
            .await
            .unwrap_err()
            .downcast::<reqwest::Error>()
            .unwrap();
        assert_eq!(error.status(), Some(StatusCode::BAD_GATEWAY));
    }

    server.abort();
    let peers = peers.lock().unwrap();
    assert_eq!(peers.len(), 2);
    assert_eq!(peers[0], peers[1]);
}
