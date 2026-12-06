use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::layer::SubscriberExt as _;
use url::Url;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

use super::GoogleDriveApi;
use crate::domain::ports::DriveApi as _;

#[test]
fn docs_calls_go_to_the_docs_host() {
    let api = GoogleDriveApi::new().unwrap();
    assert_eq!(api.docs_base_url.as_str(), "https://docs.googleapis.com/");
    assert_eq!(api.base_url.as_str(), "https://www.googleapis.com/");
}

/// Sets the W3C propagator process-wide: nextest runs each test in its own
/// process, so no other test sees it.
#[tokio::test]
async fn each_attempt_carries_the_calls_trace_context() {
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);

    let google = MockServer::start().await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "a"})))
        .mount(&google)
        .await;
    let span = tracing::info_span!("connect.api_connector.call");
    let trace_id = span.context().span().span_context().trace_id().to_string();
    let api = GoogleDriveApi::with_base_url(Url::parse(&google.uri()).unwrap()).unwrap();
    let file = api
        .get_json("token", &["files", "a"], &[])
        .instrument(span)
        .await
        .unwrap();
    assert_eq!(file["id"], "a");

    let requests = google.received_requests().await.unwrap();
    let traceparent = requests[0]
        .headers
        .get("traceparent")
        .expect("a traceparent header")
        .to_str()
        .unwrap();
    assert_eq!(traceparent.split('-').nth(1), Some(trace_id.as_str()));
}
