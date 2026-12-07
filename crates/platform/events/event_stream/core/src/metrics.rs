//! OpenTelemetry metrics for public event streams (plan 5.5), on the
//! process' global meter (`macro_entrypoint` exports it). One number per
//! process with low-cardinality attributes only; no ids.

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Histogram, UpDownCounter};
use std::sync::OnceLock;

/// The instruments.
pub struct StreamMetrics {
    /// Open streams in this process.
    pub open_streams: UpDownCounter<i64>,
    /// Streams closed, by reason (`client`, `lagged`, `revoked`,
    /// `shutdown`).
    pub closes: Counter<u64>,
    /// Milliseconds from the Kafka record's timestamp to its fan-out in
    /// this process.
    pub fan_out_lag_ms: Histogram<u64>,
    /// Events the feed dropped for capacity while younger than its
    /// retention: resuming streams replay less than two minutes.
    pub feed_evicted_early: Counter<u64>,
    /// How far back the feed reaches: the age of its oldest kept event, by
    /// when it was published, recorded as each event is kept.
    pub feed_window_ms: Gauge<u64>,
}

/// The process' instruments, created on first use.
pub fn metrics() -> &'static StreamMetrics {
    static METRICS: OnceLock<StreamMetrics> = OnceLock::new();
    METRICS.get_or_init(|| {
        let meter = opentelemetry::global::meter("event_stream");
        StreamMetrics {
            open_streams: meter
                .i64_up_down_counter("events.stream.open")
                .with_description("Open public event streams")
                .build(),
            closes: meter
                .u64_counter("events.stream.closes")
                .with_description("Public event streams closed, by reason")
                .build(),
            fan_out_lag_ms: meter
                .u64_histogram("events.stream.fan_out_lag")
                .with_unit("ms")
                .with_description("Time from a public event's Kafka record to its fan-out")
                .build(),
            feed_evicted_early: meter
                .u64_counter("events.stream.feed_evicted_early")
                .with_description(
                    "Public events the resume feed dropped for capacity before its retention",
                )
                .build(),
            feed_window_ms: meter
                .u64_gauge("events.stream.feed_window")
                .with_unit("ms")
                .with_description("Age of the oldest event the resume feed keeps")
                .build(),
        }
    })
}

/// Record one close.
pub fn record_close(reason: &'static str) {
    let metrics = metrics();
    metrics.open_streams.add(-1, &[]);
    metrics.closes.add(1, &[KeyValue::new("reason", reason)]);
}
