//! Every span this test binary opens: its name, fields, parent, links, and
//! whether it has closed. A span an ERROR event was recorded on directly also
//! carries the field `error_event`.
//!
//! Installed once as the global subscriber: tests run in parallel and reach
//! the same span callsites, and a thread-local subscriber can lose that race
//! and see a span disabled. Spans are keyed by a serial assigned when they
//! open, since the registry reuses a closed span's id; each test finds its
//! own spans by their fields or by their relation to a span it opened.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};
use tracing::Subscriber;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

/// A span's fields, as text.
pub(crate) type Fields = BTreeMap<String, String>;

/// One span this binary opened.
#[derive(Clone, Debug)]
pub(crate) struct SpanRecord {
    pub(crate) serial: u64,
    pub(crate) name: &'static str,
    pub(crate) fields: Fields,
    pub(crate) parent: Option<u64>,
    pub(crate) follows_from: Vec<u64>,
    pub(crate) closed: bool,
}

#[derive(Clone, Copy)]
struct Serial(u64);

#[derive(Default)]
struct Recorder {
    next: AtomicU64,
    spans: Mutex<BTreeMap<u64, SpanRecord>>,
}

static RECORDER: OnceLock<&'static Recorder> = OnceLock::new();

fn recorder() -> &'static Recorder {
    RECORDER.get_or_init(|| {
        let recorder: &'static Recorder = Box::leak(Box::default());
        tracing::subscriber::set_global_default(tracing_subscriber::registry().with(recorder))
            .expect("only this module installs a global subscriber in this binary");
        recorder
    })
}

/// Record spans from here on; call before the work under test.
pub(crate) fn install() {
    recorder();
}

/// Every span recorded so far.
pub(crate) fn spans() -> Vec<SpanRecord> {
    recorder().spans.lock().unwrap().values().cloned().collect()
}

struct FieldText<'a>(&'a mut Fields);

impl Visit for FieldText<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

fn serial<S: Subscriber + for<'a> LookupSpan<'a>>(
    id: &Id,
    context: &Context<'_, S>,
) -> Option<u64> {
    let span = context.span(id)?;
    let serial = span.extensions().get::<Serial>()?.0;
    Some(serial)
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for &'static Recorder {
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };
        let serial = self.next.fetch_add(1, Ordering::Relaxed);
        let parent = span
            .parent()
            .and_then(|parent| parent.extensions().get::<Serial>().map(|serial| serial.0));
        span.extensions_mut().insert(Serial(serial));
        let mut fields = Fields::new();
        attributes.record(&mut FieldText(&mut fields));
        self.spans.lock().unwrap().insert(
            serial,
            SpanRecord {
                serial,
                name: span.name(),
                fields,
                parent,
                follows_from: Vec::new(),
                closed: false,
            },
        );
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, context: Context<'_, S>) {
        if let Some(serial) = serial(id, &context)
            && let Some(record) = self.spans.lock().unwrap().get_mut(&serial)
        {
            values.record(&mut FieldText(&mut record.fields));
        }
    }

    fn on_follows_from(&self, id: &Id, follows: &Id, context: Context<'_, S>) {
        if let (Some(serial), Some(follows)) = (serial(id, &context), serial(follows, &context))
            && let Some(record) = self.spans.lock().unwrap().get_mut(&serial)
        {
            record.follows_from.push(follows);
        }
    }

    /// Marks a span `error_event` when an ERROR event is recorded on it
    /// directly, which is what makes an exporter mark the span an error.
    fn on_event(&self, event: &tracing::Event<'_>, context: Context<'_, S>) {
        if *event.metadata().level() == tracing::Level::ERROR
            && let Some(span) = context.event_span(event)
            && let Some(serial) = span.extensions().get::<Serial>().map(|serial| serial.0)
            && let Some(record) = self.spans.lock().unwrap().get_mut(&serial)
        {
            record
                .fields
                .insert("error_event".to_owned(), "true".to_owned());
        }
    }

    fn on_close(&self, id: Id, context: Context<'_, S>) {
        if let Some(serial) = serial(&id, &context)
            && let Some(record) = self.spans.lock().unwrap().get_mut(&serial)
        {
            record.closed = true;
        }
    }
}
