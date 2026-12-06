use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
use reqwest::{Method, header::HeaderMap};
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::layer::SubscriberExt as _;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};

use super::VendorMcp;

/// Sets the W3C propagator process-wide: nextest runs each test in its own
/// process, so no other test sees it.
#[tokio::test]
async fn the_vendor_request_carries_the_span_trace_context() {
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);

    let vendor = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&vendor)
        .await;
    let span = tracing::info_span!("connect.mcp.proxy");
    let trace_id = span.context().span().span_context().trace_id().to_string();
    let response = VendorMcp::new()
        .unwrap()
        .send(
            Method::POST,
            &format!("{}/mcp", vendor.uri()),
            HeaderMap::new(),
            "token",
            reqwest::Body::from("{}"),
            1,
        )
        .instrument(span)
        .await
        .unwrap();
    assert_eq!(response.status(), 200);

    let requests = vendor.received_requests().await.unwrap();
    let traceparent = requests[0]
        .headers
        .get("traceparent")
        .expect("a traceparent header")
        .to_str()
        .unwrap();
    assert_eq!(traceparent.split('-').nth(1), Some(trace_id.as_str()));
}
