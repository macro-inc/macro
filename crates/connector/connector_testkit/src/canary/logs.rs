//! The process's `tracing` output, captured for canary scans.
//!
//! [`capture`] installs, once per process, a global subscriber that formats
//! every event and every span's fields (those given when the span opens and
//! those recorded later), at every level, into one buffer. Span lines carry
//! the span's ID (`opened #7`, `recorded #7`), which the subscriber reuses
//! once the span closes.
//! `#[tracing::instrument]` records a function's arguments by `Debug`, so a
//! credential passed to an instrumented function shows up here. Set
//! `RUST_LOG` to also print the logs to the test's output.

use std::error::Error;
use std::fmt::{Debug, Write};
use std::sync::{Mutex, OnceLock, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::{EnvFilter, Layer};

/// Every line captured so far, in order, from every thread.
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static INSTALLED: OnceLock<()> = OnceLock::new();

/// Starts capturing, once per process; later calls do nothing. Panics if
/// another global subscriber was installed first: what it receives would be
/// invisible to the scans.
pub fn capture() {
    INSTALLED.get_or_init(|| {
        let print = EnvFilter::try_from_default_env().ok().map(|filter| {
            tracing_subscriber::fmt::layer()
                .with_test_writer()
                .with_filter(filter)
        });
        let subscriber = tracing_subscriber::registry().with(Capture).with(print);
        tracing::subscriber::set_global_default(subscriber).unwrap_or_else(|e| {
            panic!(
                "connector_testkit captures tracing output for canary scans, but another \
                 global subscriber was installed first ({e}); set RUST_LOG to print logs instead"
            )
        });
    });
}

/// How many lines have been captured so far.
pub fn len() -> usize {
    lines().len()
}

/// The lines captured since there were `start`.
pub fn since(start: usize) -> Vec<String> {
    lines().get(start..).unwrap_or_default().to_vec()
}

fn lines() -> std::sync::MutexGuard<'static, Vec<String>> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Formats events and span fields into [`LINES`].
struct Capture;

impl<S> Layer<S> for Capture
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let meta = attrs.metadata();
        let mut line = start(&format!(
            "span {}::{} opened #{}",
            meta.target(),
            meta.name(),
            id.into_u64()
        ));
        attrs.record(&mut Fields(&mut line));
        lines().push(line);
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let name = ctx.metadata(id).map_or("?", |m| m.name());
        let mut line = start(&format!("span {name} recorded #{}", id.into_u64()));
        values.record(&mut Fields(&mut line));
        lines().push(line);
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut line = start(&format!("event {} {}", meta.level(), meta.target()));
        event.record(&mut Fields(&mut line));
        lines().push(line);
    }
}

/// A line's head: the thread (a test's name, or a runtime worker) and what
/// happened.
fn start(what: &str) -> String {
    let thread = std::thread::current();
    format!("[{}] {what}:", thread.name().unwrap_or("?"))
}

/// Appends ` name=value` for each field.
struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        let _ = write!(self.0, " {}={value}", field.name());
    }

    fn record_bytes(&mut self, field: &Field, value: &[u8]) {
        let _ = write!(
            self.0,
            " {}={}",
            field.name(),
            String::from_utf8_lossy(value)
        );
    }

    fn record_error(&mut self, field: &Field, value: &(dyn Error + 'static)) {
        let _ = write!(self.0, " {}={value} ({value:?})", field.name());
        let mut source = value.source();
        while let Some(cause) = source {
            let _ = write!(self.0, " caused by {cause} ({cause:?})");
            source = cause.source();
        }
    }
}
