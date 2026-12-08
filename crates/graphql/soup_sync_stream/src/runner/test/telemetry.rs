//! What the `soup.sync_stream` span records when the stream ends.

use super::*;
use std::collections::{BTreeMap, HashMap};
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

/// The last value of each field recorded on each span, by span name, while
/// installed.
#[derive(Clone, Default)]
pub(super) struct SpanFields(Arc<Mutex<HashMap<&'static str, BTreeMap<&'static str, String>>>>);

impl SpanFields {
    /// Captures the spans of the current thread until the guard drops.
    pub(super) fn install() -> (Self, tracing::subscriber::DefaultGuard) {
        let fields = Self::default();
        let guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(fields.clone()));
        tracing::callsite::rebuild_interest_cache();
        (fields, guard)
    }

    /// The stream span's `field`, if it was recorded.
    pub(super) fn stream(&self, field: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .get(STREAM_SPAN)
            .and_then(|fields| fields.get(field).cloned())
    }

    fn record(&self, span: &'static str, record: impl FnOnce(&mut FieldValues<'_>)) {
        let mut spans = self.0.lock().unwrap();
        record(&mut FieldValues(spans.entry(span).or_default()));
    }
}

impl<S> tracing_subscriber::Layer<S> for SpanFields
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: Context<'_, S>,
    ) {
        self.record(attrs.metadata().name(), |fields| attrs.record(fields));
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        ctx: Context<'_, S>,
    ) {
        if let Some(span) = ctx.span(id) {
            self.record(span.name(), |fields| values.record(fields));
        }
    }
}

struct FieldValues<'a>(&'a mut BTreeMap<&'static str, String>);

impl Visit for FieldValues<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name(), format!("{value:?}"));
    }
}

#[test]
fn a_stream_that_ends_in_error_is_an_error_span() {
    let (spans, _guard) = SpanFields::install();
    let mut telemetry = StreamTelemetry::start(&test_plan(Vec::new()));
    telemetry.end = Some(EndReason::Error);

    drop(telemetry);

    assert_eq!(spans.stream("otel.status_code").as_deref(), Some("ERROR"));
    assert_eq!(
        spans.stream("otel.status_description").as_deref(),
        Some(STREAM_FAILED)
    );
    assert_eq!(spans.stream("sync.end_reason").as_deref(), Some("error"));
}

#[test]
fn a_stream_that_ends_complete_is_not_an_error_span() {
    let (spans, _guard) = SpanFields::install();
    let mut telemetry = StreamTelemetry::start(&test_plan(Vec::new()));
    telemetry.end = Some(EndReason::Complete);

    drop(telemetry);

    assert_eq!(spans.stream("otel.status_code"), None);
    assert_eq!(spans.stream("sync.end_reason").as_deref(), Some("complete"));
}
