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
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::propagation::{Extractor, Injector};
use opentelemetry::trace::TraceContextExt as _;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;
use tokio::time::Instant;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

/// The NOTIFY channel AI usage changes are announced on.
pub const USAGE_CHANGED_CHANNEL: &str = "ai_usage_changed";

/// The fewest a process announces one seat's counted usage: an agent's run
/// makes many model calls in a burst, and each NOTIFY is a commit Postgres
/// serializes. A notice carries no numbers, so one after the burst's last
/// row says all the others would.
pub const SEAT_ANNOUNCE_GAP: Duration = Duration::from_secs(1);
/// Seats tracked for coalescing before idle ones are dropped.
const SEAT_ANNOUNCE_CAPACITY: usize = 4096;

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

/// One seat's announcements in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SeatAnnouncement {
    /// When the last announcement went out (or is due to).
    sent: Instant,
    /// Whether one is waiting for the gap to pass.
    pending: bool,
}

/// What to do with a counted row, given the seat's announcements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Announce {
    /// Announce it now.
    Now,
    /// Announce once `Duration` has passed: one is due then for this row and
    /// any others before it.
    After(Duration),
    /// An announcement already waiting goes out after this row.
    Covered,
}

fn plan(seat: Option<SeatAnnouncement>, now: Instant) -> Announce {
    match seat {
        Some(SeatAnnouncement { pending: true, .. }) => Announce::Covered,
        Some(SeatAnnouncement { sent, .. }) if now < sent + SEAT_ANNOUNCE_GAP => {
            Announce::After(sent + SEAT_ANNOUNCE_GAP - now)
        }
        _ => Announce::Now,
    }
}

static SEATS: LazyLock<Mutex<HashMap<String, SeatAnnouncement>>> = LazyLock::new(Mutex::default);

/// Announce that a counted row for `seat` committed, off the caller's path:
/// at most once per [`SEAT_ANNOUNCE_GAP`] per seat in this process, and
/// always after the last row. Failures are logged.
pub fn announce_counted(pool: &PgPool, seat: MacroUserIdStr<'static>) {
    let now = Instant::now();
    let delay = {
        let mut seats = SEATS.lock().unwrap_or_else(PoisonError::into_inner);
        if seats.len() >= SEAT_ANNOUNCE_CAPACITY {
            seats.retain(|_, seat| seat.pending || now < seat.sent + SEAT_ANNOUNCE_GAP);
        }
        let key = seat.as_ref().to_owned();
        match plan(seats.get(&key).copied(), now) {
            Announce::Covered => return,
            Announce::Now => {
                seats.insert(
                    key,
                    SeatAnnouncement {
                        sent: now,
                        pending: false,
                    },
                );
                None
            }
            Announce::After(delay) => {
                seats.insert(
                    key,
                    SeatAnnouncement {
                        sent: now + delay,
                        pending: true,
                    },
                );
                Some(delay)
            }
        }
    };
    let notice = UsageChangeNotice::current(UsageChange::Seat(seat));
    let pool = pool.clone();
    tokio::spawn(
        async move {
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
                if let UsageChange::Seat(seat) = &notice.change
                    && let Some(entry) = SEATS
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get_mut(seat.as_ref())
                {
                    entry.pending = false;
                }
            }
            if let Err(error) = notify(&pool, &notice).await {
                tracing::warn!(error = ?error, "failed to announce counted ai usage");
            }
        }
        .in_current_span(),
    );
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
