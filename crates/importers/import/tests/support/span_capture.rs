//! Test support: every field any span records, to assert what traces carry.

use std::sync::{Arc, Mutex};

/// Every field any span recorded, as `(name, value)`.
#[derive(Clone, Default)]
pub(crate) struct SpanFields(pub(crate) Arc<Mutex<Vec<(String, String)>>>);

impl SpanFields {
    /// Capture spans on this thread until the guard drops.
    pub(crate) fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        use tracing_subscriber::layer::SubscriberExt;
        let fields = Self::default();
        let guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(fields.clone()));
        (fields, guard)
    }

    /// What was recorded so far.
    pub(crate) fn recorded(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().clone()
    }
}

impl tracing::field::Visit for SpanFields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .push((field.name().to_string(), format!("{value:?}")));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for SpanFields {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        attrs.record(&mut self.clone());
    }

    fn on_record(
        &self,
        _id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        values.record(&mut self.clone());
    }

    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        event.record(&mut self.clone());
    }
}
