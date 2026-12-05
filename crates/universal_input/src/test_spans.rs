//! The fields of closed spans, for tests that check what a trace records.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{Arc, Mutex, OnceLock};
use tracing::Subscriber;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

#[derive(Clone)]
struct ClosedSpan {
    name: &'static str,
    parent: Option<&'static str>,
    fields: BTreeMap<String, String>,
}

#[derive(Clone, Default)]
struct ClosedSpans(Arc<Mutex<Vec<ClosedSpan>>>);

struct Fields(BTreeMap<String, String>);

struct FieldText<'a>(&'a mut BTreeMap<String, String>);

impl Visit for FieldText<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for ClosedSpans {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = BTreeMap::new();
        attrs.record(&mut FieldText(&mut fields));
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(Fields(fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(fields) = span.extensions_mut().get_mut::<Fields>()
        {
            values.record(&mut FieldText(&mut fields.0));
        }
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(&id) else {
            return;
        };
        let Some(Fields(fields)) = span.extensions_mut().remove::<Fields>() else {
            return;
        };
        self.0.lock().unwrap().push(ClosedSpan {
            name: span.name(),
            parent: span.parent().map(|parent| parent.name()),
            fields,
        });
    }
}

static CLOSED: OnceLock<ClosedSpans> = OnceLock::new();

/// Installs the global subscriber that keeps every closed span, once per test
/// binary. Tests in it reach the same callsites with no subscriber of their
/// own, and a thread-local one can lose that race and see the span disabled.
pub(crate) fn install() {
    CLOSED.get_or_init(|| {
        let spans = ClosedSpans::default();
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(spans.clone()))
            .expect("no other test in this binary installs a global subscriber");
        spans
    });
}

/// The fields of the closed spans named `name` directly under a span named
/// `parent`, in the order they closed. Give each test its own parent name.
pub(crate) fn closed(name: &str, parent: &str) -> Vec<BTreeMap<String, String>> {
    install();
    CLOSED
        .get()
        .map(|spans| {
            spans
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|span| span.name == name && span.parent == Some(parent))
                .map(|span| span.fields.clone())
                .collect()
        })
        .unwrap_or_default()
}
