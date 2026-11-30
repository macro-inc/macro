//! The sync stream's metrics: how full each task's streams and page slots
//! are, why streams are refused, and how often the budget store fails.

use super::{OPEN_STREAMS, PAGE_TURNS};
use opentelemetry::{
    KeyValue,
    metrics::{Counter, ObservableGauge},
};
use std::sync::LazyLock;

const METER: &str = "document_storage_service";
const REASON: &str = "reason";

/// Why a stream was refused, as the `reason` of `soup_sync.stream.refusals`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RefusalReason {
    /// 409: the user has a stream open on this task.
    AlreadyOpen,
    /// 429: the task holds its most open streams.
    Full,
    /// 429: the user's budget is spent.
    Budget,
    /// 403: the kill switch is on.
    Disabled,
    /// 400: the body is not a valid request.
    BadRequest,
    /// 426: the client speaks another protocol.
    Protocol,
}

impl RefusalReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::AlreadyOpen => "already_open",
            Self::Full => "full",
            Self::Budget => "budget",
            Self::Disabled => "disabled",
            Self::BadRequest => "bad_request",
            Self::Protocol => "protocol",
        }
    }
}

pub(super) struct StreamMetrics {
    refusals: Counter<u64>,
    budget_unavailable: Counter<u64>,
    _open: ObservableGauge<u64>,
    _page_slots: ObservableGauge<u64>,
    _waiting: ObservableGauge<u64>,
}

/// Registered when the task's first stream request arrives
/// (`sync_stream_handler` forces it), so the gauges report from then on
/// whether or not a stream is ever refused, and a task that never streams
/// exports none.
pub(super) static METRICS: LazyLock<StreamMetrics> = LazyLock::new(|| {
    let meter = opentelemetry::global::meter(METER);
    StreamMetrics {
        refusals: meter
            .u64_counter("soup_sync.stream.refusals")
            .with_description("Sync streams refused, by reason")
            .build(),
        budget_unavailable: meter
            .u64_counter("soup_sync.budget.unavailable")
            .with_description("Sync streams whose budget store did not answer; they run uncharged")
            .build(),
        _open: meter
            .u64_observable_gauge("soup_sync.streams.open")
            .with_description("Sync streams open on the task")
            .with_callback(|observer| observer.observe(count(OPEN_STREAMS.len()), &[]))
            .build(),
        _page_slots: meter
            .u64_observable_gauge("soup_sync.page_slots.used")
            .with_description("Sync stream pages running on the task")
            .with_callback(|observer| observer.observe(count(PAGE_TURNS.usage().busy), &[]))
            .build(),
        _waiting: meter
            .u64_observable_gauge("soup_sync.turns.waiting")
            .with_description("Sync streams waiting for a page slot on the task")
            .with_callback(|observer| observer.observe(count(PAGE_TURNS.usage().waiting), &[]))
            .build(),
    }
});

impl StreamMetrics {
    pub(super) fn refused(&self, reason: RefusalReason) {
        self.refusals
            .add(1, &[KeyValue::new(REASON, reason.as_str())]);
    }

    /// A stream found the budget store unavailable; counted once per stream.
    pub(super) fn budget_unavailable(&self) {
        self.budget_unavailable.add(1, &[]);
    }
}

fn count(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}
