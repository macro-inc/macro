//! Keeps model answers that rig failed to parse out of every log sink.
//!
//! rig logs a Gemini response or OpenAI(-compatible) stream chunk it can't parse as an
//! error with the whole body or chunk attached. [`WithholdModelOutput`] wraps the
//! subscriber and swaps each such event for a warning that carries only the provider,
//! the parse error's kind and the content's length. The warning is emitted in the
//! current span, so it keeps the trace and span ids.

use std::fmt::{self, Write as _};

use tracing::field::{Field, FieldSet, Value, Visit};
use tracing::metadata::Kind;
use tracing::span;
use tracing::subscriber::Interest;
use tracing::{Dispatch, Event, Level, Metadata, Subscriber};
use tracing_core::callsite::{DefaultCallsite, Identifier};
use tracing_subscriber::filter::LevelFilter;

/// rig's Gemini and OpenAI provider modules; OpenAI-compatible streaming lives under `openai`.
const MODEL_OUTPUT_TARGETS: &[&str] =
    &["rig_core::providers::gemini", "rig_core::providers::openai"];

/// Whether this callsite is one of rig's parse-failure errors that attach a model answer: the
/// response `body`, or the raw stream chunk as an explicit `message` field beside the log message.
/// Decided from the callsite alone.
pub(crate) fn carries_model_output(metadata: &Metadata<'_>) -> bool {
    let fields = metadata.fields();
    metadata.is_event()
        && *metadata.level() == Level::ERROR
        && crate::under_any(MODEL_OUTPUT_TARGETS, metadata.target())
        && (fields.field("body").is_some()
            || fields
                .iter()
                .filter(|field| field.name() == "message")
                .count()
                > 1)
}

static WITHHELD_FIELDS: &[&str] = &["message", "provider", "source", "error_kind", "bytes"];
static WITHHELD_CALLSITE: DefaultCallsite = DefaultCallsite::new(&WITHHELD);
static WITHHELD: Metadata<'static> = Metadata::new(
    "model output withheld",
    module_path!(),
    Level::WARN,
    Some(file!()),
    Some(line!()),
    Some(module_path!()),
    FieldSet::new(WITHHELD_FIELDS, Identifier(&WITHHELD_CALLSITE)),
    Kind::EVENT,
);

/// A subscriber that delivers rig's model-output parse failures to `inner` only as a
/// content-free warning. Everything else passes through unchanged.
pub struct WithholdModelOutput<S> {
    inner: S,
}

impl<S: Subscriber> WithholdModelOutput<S> {
    /// Wraps `inner`, the full subscriber stack.
    pub fn new(inner: S) -> Self {
        WITHHELD_CALLSITE.register();
        Self { inner }
    }

    /// Delivers the replacement warning the way `Event::dispatch` delivers any event.
    fn withhold(&self, event: &Event<'_>) {
        if !self.inner.enabled(&WITHHELD) {
            return;
        }
        // "other" stays only if rig recorded no `error` field.
        let mut summary = Summary {
            error_kind: "other",
            bytes: 0,
        };
        event.record(&mut summary);
        let target = event.metadata().target();
        let provider = if target.starts_with("rig_core::providers::gemini") {
            "gemini"
        } else {
            "openai"
        };
        let source = if event.metadata().fields().field("body").is_some() {
            "response"
        } else {
            "stream_chunk"
        };
        let fields = WITHHELD.fields();
        // In `WITHHELD_FIELDS` order.
        let mut declared = fields.iter();
        let (
            Some(message),
            Some(provider_field),
            Some(source_field),
            Some(kind_field),
            Some(bytes_field),
        ) = (
            declared.next(),
            declared.next(),
            declared.next(),
            declared.next(),
            declared.next(),
        )
        else {
            return;
        };
        let text = format_args!("rig could not parse a model answer; its content is withheld");
        let values: [(&Field, Option<&dyn Value>); 5] = [
            (&message, Some(&text)),
            (&provider_field, Some(&provider)),
            (&source_field, Some(&source)),
            (&kind_field, Some(&summary.error_kind)),
            (&bytes_field, Some(&summary.bytes)),
        ];
        let values = fields.value_set(&values);
        let replacement = Event::new(&WITHHELD, &values);
        if self.inner.event_enabled(&replacement) {
            self.inner.event(&replacement);
        }
    }
}

/// The content-free facts about a withheld event.
struct Summary {
    error_kind: &'static str,
    bytes: u64,
}

impl Visit for Summary {
    fn record_str(&mut self, field: &Field, value: &str) {
        // The explicit `message = chunk`; the log message itself arrives as `fmt::Arguments`.
        if matches!(field.name(), "message" | "body") {
            self.bytes = value.len() as u64;
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        match field.name() {
            "body" => {
                let mut counter = ByteCount(0);
                let _ = write!(counter, "{value:?}");
                self.bytes = counter.0;
            }
            "error" => self.error_kind = serde_error_kind(&format!("{value:?}")),
            _ => {}
        }
    }
}

struct ByteCount(u64);

impl fmt::Write for ByteCount {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0 += s.len() as u64;
        Ok(())
    }
}

/// serde_json's error category (eof, syntax, data) from its message, which may quote the input,
/// so only the category leaves this function. Accepts both its `Display` and `Debug` forms.
/// Like serde_json's `classify`, anything that isn't eof or a fixed syntax message is data.
fn serde_error_kind(error: &str) -> &'static str {
    const SYNTAX: &[&str] = &[
        "expected ",
        "trailing ",
        "key must be",
        "control character",
        "invalid escape",
        "invalid number",
        "number out of range",
        "invalid unicode",
        "lone leading surrogate",
        "unexpected end of hex escape",
        "recursion limit exceeded",
        "invalid value: expected key to be a number in quotes",
        "float key must be finite",
    ];
    let message = error.strip_prefix("Error(\"").unwrap_or(error);
    if message.starts_with("EOF while parsing") {
        "eof"
    } else if SYNTAX.iter().any(|prefix| message.starts_with(prefix)) {
        "syntax"
    } else {
        "data"
    }
}

impl<S: Subscriber> Subscriber for WithholdModelOutput<S> {
    fn on_register_dispatch(&self, subscriber: &Dispatch) {
        self.inner.on_register_dispatch(subscriber);
    }

    fn register_callsite(&self, metadata: &'static Metadata<'static>) -> Interest {
        if carries_model_output(metadata) {
            Interest::always()
        } else {
            self.inner.register_callsite(metadata)
        }
    }

    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        carries_model_output(metadata) || self.inner.enabled(metadata)
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        self.inner.max_level_hint()
    }

    fn new_span(&self, span: &span::Attributes<'_>) -> span::Id {
        self.inner.new_span(span)
    }

    fn record(&self, span: &span::Id, values: &span::Record<'_>) {
        self.inner.record(span, values);
    }

    fn record_follows_from(&self, span: &span::Id, follows: &span::Id) {
        self.inner.record_follows_from(span, follows);
    }

    fn event_enabled(&self, event: &Event<'_>) -> bool {
        carries_model_output(event.metadata()) || self.inner.event_enabled(event)
    }

    fn event(&self, event: &Event<'_>) {
        if carries_model_output(event.metadata()) {
            self.withhold(event);
        } else {
            self.inner.event(event);
        }
    }

    fn enter(&self, span: &span::Id) {
        self.inner.enter(span);
    }

    fn exit(&self, span: &span::Id) {
        self.inner.exit(span);
    }

    fn clone_span(&self, id: &span::Id) -> span::Id {
        self.inner.clone_span(id)
    }

    #[expect(
        deprecated,
        reason = "Subscriber::drop_span must still be forwarded to the wrapped subscriber"
    )]
    fn drop_span(&self, id: span::Id) {
        self.inner.drop_span(id);
    }

    fn try_close(&self, id: span::Id) -> bool {
        self.inner.try_close(id)
    }

    fn current_span(&self) -> tracing_core::span::Current {
        self.inner.current_span()
    }

    unsafe fn downcast_raw(&self, id: std::any::TypeId) -> Option<*const ()> {
        if id == std::any::TypeId::of::<Self>() {
            return Some(self as *const Self as *const ());
        }
        // SAFETY: forwards to the wrapped subscriber, which upholds the same contract.
        unsafe { self.inner.downcast_raw(id) }
    }
}
