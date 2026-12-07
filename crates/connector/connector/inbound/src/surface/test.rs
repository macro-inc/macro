use std::sync::{Arc, OnceLock};

use axum::body::Body;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry::{KeyValue, Value};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing_subscriber::layer::SubscriberExt as _;

use super::SURFACE_ATTRIBUTE;
use crate::test::{Stub, edge, send};
use crate::{private_router, public_router};

/// The spans every thread of this test binary exports. Installed as the
/// global default: a scoped default races other tests' threads for callsite
/// interest. Tests pick their own spans out by request ID.
fn exporter() -> &'static InMemorySpanExporter {
    static EXPORTER: OnceLock<InMemorySpanExporter> = OnceLock::new();
    EXPORTER.get_or_init(|| {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        tracing::subscriber::set_global_default(
            tracing_subscriber::registry()
                .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("surface-test"))),
        )
        .unwrap();
        exporter
    })
}

fn attribute(attributes: &[KeyValue], name: &str) -> Option<String> {
    attributes
        .iter()
        .find(|kv| kv.key.as_str() == name)
        .map(|kv| match &kv.value {
            Value::String(s) => s.as_str().to_owned(),
            other => other.to_string(),
        })
}

/// The `connector.surface` of each exported request span for `request_id`.
fn surfaces(request_id: &str) -> Vec<Option<String>> {
    exporter()
        .get_finished_spans()
        .unwrap()
        .into_iter()
        .filter(|span| {
            span.name == "http.request"
                && attribute(&span.attributes, "request.id").as_deref() == Some(request_id)
        })
        .map(|span| attribute(&span.attributes, SURFACE_ATTRIBUTE))
        .collect()
}

fn get(path: &str, request_id: &str) -> http::Request<Body> {
    http::Request::get(path)
        .header("x-request-id", request_id)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn each_router_marks_its_request_spans_with_its_surface() {
    exporter();
    let stub = Arc::new(Stub::default());

    // No token: refused, but the request span is still made and marked.
    send(
        private_router(edge(&stub)),
        get("/providers", "surface-private"),
    )
    .await;
    send(
        public_router(edge(&stub)),
        get("/installed", "surface-public"),
    )
    .await;

    assert_eq!(surfaces("surface-private"), [Some("private".to_owned())]);
    assert_eq!(surfaces("surface-public"), [Some("public".to_owned())]);
}
