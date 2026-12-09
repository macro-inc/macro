use crate::core::trace::{self, SpanContext};

const RANDOM: trace::RandomIds = [7; 24];

#[test]
fn a_child_span_joins_the_trace_in_traceparent() {
    let parent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let span = SpanContext::start(Some(parent), &RANDOM);

    assert_eq!(span.trace_id, "4bf92f3577b34da6a3ce929d0e0e4736");
    assert_eq!(span.parent_span_id.as_deref(), Some("00f067aa0ba902b7"));
    assert_eq!(span.span_id.len(), 16);
    assert_eq!(
        span.traceparent(),
        format!("00-4bf92f3577b34da6a3ce929d0e0e4736-{}-01", span.span_id)
    );

    let root = SpanContext::start(
        Some("00-00000000000000000000000000000000-00f067aa0ba902b7-01"),
        &RANDOM,
    );
    assert_eq!(root.parent_span_id, None);
    assert_eq!(trace::parse_traceparent("garbage"), None);
}
