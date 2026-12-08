use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::layer::SubscriberExt as _;

use super::{current, link};
use crate::models::{TEAM_MEMBER_JOINED_EVENT_TYPE, queue_message::QueueMessage};

#[test]
fn durable_notification_hops_link_to_the_span_that_published_them() {
    opentelemetry::global::set_text_map_propagator(TraceContextPropagator::new());
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);

    let send = tracing::info_span!(parent: None, "notification.send_ping");
    let sent_from = send.context().span().span_context().clone();
    let carrier = send.in_scope(current);
    assert!(carrier.contains_key("traceparent"));
    assert!(
        carrier
            .keys()
            .all(|key| key == "traceparent" || key == "tracestate")
    );

    let wire = serde_json::to_string(&carrier).unwrap();
    let received = serde_json::from_str(&wire).unwrap();
    let process = tracing::info_span!(parent: None, "notification.ingress.process");
    link(&process, &received);

    type DeliveryMessage = QueueMessage<'static, serde_json::Value, serde_json::Value>;
    let delivery_payload = serde_json::json!({
        "message_type": TEAM_MEMBER_JOINED_EVENT_TYPE,
        "content": {
            "Ios": {
                "notif": { "aps": {}, "notificationId": "123e4567-e89b-42d3-a456-426614174000" },
                "attributes": { "push_type": "Alert", "collapse_key": "team-join" },
                "ios_device_endpoints": {}
            }
        }
    });
    let from_old_ingress: DeliveryMessage =
        serde_json::from_value(delivery_payload.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&from_old_ingress).unwrap(),
        delivery_payload
    );

    let published_from = process.context().span().span_context().clone();
    let delivery = process.in_scope(|| from_old_ingress.with_delivery_trace_context());
    let wire = serde_json::to_value(delivery).unwrap();
    assert!(wire["trace_context"]["traceparent"].is_string());
    let received: DeliveryMessage = serde_json::from_value(wire).unwrap();

    let mut other_payload = delivery_payload;
    other_payload["message_type"] = serde_json::json!("channel_message_send");
    let other: DeliveryMessage = serde_json::from_value(other_payload.clone()).unwrap();
    let other = process.in_scope(|| other.with_delivery_trace_context());
    assert_eq!(serde_json::to_value(&other).unwrap(), other_payload);

    let delivery = tracing::info_span!(parent: None, "notification.egress.deliver");
    delivery.in_scope(|| received.link_delivery_trace());
    drop(delivery);
    drop(process);
    drop(send);

    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let process = spans
        .iter()
        .find(|span| span.name == "notification.ingress.process")
        .unwrap();
    assert_eq!(process.links.links.len(), 1);
    let linked = &process.links.links[0].span_context;
    assert_eq!(linked.trace_id(), sent_from.trace_id());
    assert_eq!(linked.span_id(), sent_from.span_id());
    assert_ne!(process.span_context.trace_id(), sent_from.trace_id());

    let delivery = spans
        .iter()
        .find(|span| span.name == "notification.egress.deliver")
        .unwrap();
    assert_eq!(delivery.links.links.len(), 1);
    let linked = &delivery.links.links[0].span_context;
    assert_eq!(linked.trace_id(), published_from.trace_id());
    assert_eq!(linked.span_id(), published_from.span_id());
}

#[test]
fn a_message_without_context_is_left_unlinked() {
    let span = tracing::Span::none();
    link(&span, &Default::default());
    assert!(current().is_empty());
}
