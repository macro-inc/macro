//! The Postgres channel that announces AI usage changes.
//!
//! A writer sends one NOTIFY on [`USAGE_CHANGED_CHANNEL`] after its change
//! commits; every process that shows usage live LISTENs on it (the
//! `ai_billing` realtime listener in the document storage service). Postgres
//! delivers a notification only once its transaction commits, to every
//! listening connection, so each listener task sees every change made while
//! it listens. A notice is only a wake-up: it names an account and the
//! writer's trace, never numbers.

#[cfg(test)]
mod test;

use crate::domain::UsageChange;
use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::trace::TraceContextExt as _;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::HashMap;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// The NOTIFY channel AI usage changes are announced on.
pub const USAGE_CHANGED_CHANNEL: &str = "ai_usage_changed";

const TRACEPARENT: &str = "traceparent";

/// One NOTIFY payload: the change and the trace of the write that made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageChangeNotice {
    /// Whose position moved.
    #[serde(flatten)]
    pub change: UsageChange,
    /// The writer's W3C `traceparent`, when it was traced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

impl UsageChangeNotice {
    /// A notice for `change`, carrying the current span's trace.
    pub fn current(change: UsageChange) -> Self {
        Self {
            change,
            traceparent: traceparent_of(&tracing::Span::current()),
        }
    }
}

/// Announce `notice` on [`USAGE_CHANGED_CHANNEL`]. Sent on its own, outside
/// any transaction: callers send it after their write committed.
pub async fn notify(pool: &PgPool, notice: &UsageChangeNotice) -> Result<(), NotifyError> {
    let payload = serde_json::to_string(notice).map_err(NotifyError::Encode)?;
    sqlx::query!(
        "SELECT pg_notify($1, $2) AS sent",
        USAGE_CHANGED_CHANNEL,
        payload
    )
    .fetch_one(pool)
    .await
    .map_err(NotifyError::Database)?;
    Ok(())
}

/// Why a notice was not sent.
#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    /// The notice could not be encoded.
    #[error("failed to encode an ai usage change notice")]
    Encode(#[source] serde_json::Error),
    /// Postgres refused or could not be reached.
    #[error("failed to send an ai usage change notice")]
    Database(#[source] sqlx::Error),
}

struct Carrier<'a>(&'a mut HashMap<String, String>);

impl Injector for Carrier<'_> {
    fn set(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
}

struct Single<'a>(&'a str);

impl Extractor for Single<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        (key == TRACEPARENT).then_some(self.0)
    }

    fn keys(&self) -> Vec<&str> {
        vec![TRACEPARENT]
    }
}

/// `span`'s W3C `traceparent`, when it has a valid trace context.
pub fn traceparent_of(span: &tracing::Span) -> Option<String> {
    let context = span.context();
    if !context.span().span_context().is_valid() {
        return None;
    }
    let mut carrier = HashMap::new();
    opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.inject_context(&context, &mut Carrier(&mut carrier));
    });
    carrier.remove(TRACEPARENT)
}

/// Make `span`, not yet entered, a child of the span `traceparent` names.
/// Missing or malformed context leaves it where it is.
pub fn adopt(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Single(traceparent))
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}
