//! OpenTelemetry metrics for duplicate detection.

use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Gauge, Meter};

/// Meter name the crate's instruments are registered under.
const METER_NAME: &str = "task_dedup";

/// The crate's metric instruments.
#[derive(Clone)]
pub(crate) struct DedupMetrics {
    /// `task_dedup.jobs`: detection jobs by `outcome`.
    jobs: Counter<u64>,
    /// `task_dedup.judge_calls`: judge model calls made.
    judge_calls: Counter<u64>,
    /// `task_dedup.queue.depth`: jobs waiting to run.
    queue_depth: Gauge<u64>,
}

impl DedupMetrics {
    /// Instruments on the process-wide meter provider.
    pub(crate) fn global() -> Self {
        Self::with_meter(&opentelemetry::global::meter(METER_NAME))
    }

    fn with_meter(meter: &Meter) -> Self {
        Self {
            jobs: meter
                .u64_counter("task_dedup.jobs")
                .with_description("Task duplicate detection jobs by outcome")
                .build(),
            judge_calls: meter
                .u64_counter("task_dedup.judge_calls")
                .with_description("Task duplicate judge model calls")
                .build(),
            queue_depth: meter
                .u64_gauge("task_dedup.queue.depth")
                .with_description("Task duplicate detection jobs waiting to run")
                .build(),
        }
    }

    pub(crate) fn job(&self, outcome: &'static str) {
        self.jobs.add(1, &[KeyValue::new("outcome", outcome)]);
    }

    pub(crate) fn judge_calls(&self, calls: usize) {
        if calls > 0 {
            self.judge_calls.add(calls as u64, &[]);
        }
    }

    pub(crate) fn queue_depth(&self, depth: usize) {
        self.queue_depth.record(depth as u64, &[]);
    }
}
