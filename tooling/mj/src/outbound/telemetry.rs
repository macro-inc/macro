//! Sending telemetry without ever slowing or breaking the command.
//!
//! Requests go out on a helper thread and mj waits for them only until a
//! deadline; a request still resolving or connecting then is abandoned (the
//! process exits under it). A failure counts as a dropped export and marks
//! the collector unreachable for a while, so machines off the tailnet (CI,
//! other people's laptops) pay the timeout once, not on every command. The
//! next export that gets through reports how many were dropped.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::core::measurement::Telemetry;
use crate::core::report::Batch;
use crate::outbound::config::Settings;

mod otlp_json;

pub const TRACES_PATH: &str = "/v1/traces";
pub const METRICS_PATH: &str = "/v1/metrics";

/// How long an export may delay the command's exit.
pub const EXPORT_BUDGET: Duration = Duration::from_millis(200);
/// How long to skip exporting after a failure.
const UNREACHABLE_BACKOFF: Duration = Duration::from_secs(300);

const UNREACHABLE_UNTIL_FILE: &str = "unreachable-until";
const DROPPED_FILE: &str = "dropped-exports";

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the collector failed recently; skipping until the backoff ends")]
    BackingOff,
    #[error("no answer within {0:?}")]
    Timeout(Duration),
    #[error("request to {url} failed: {source}")]
    Request {
        url: String,
        #[source]
        source: Box<ureq::Error>,
    },
}

pub struct Exporter {
    collector_url: String,
    state_directory: PathBuf,
}

/// Requests in flight on a helper thread.
pub struct Pending {
    receiver: mpsc::Receiver<Result<(), ExportError>>,
    sent_at: Instant,
}

impl Exporter {
    pub fn new(settings: &Settings) -> Exporter {
        Exporter {
            collector_url: settings.collector_url.clone(),
            state_directory: settings.state_directory.clone(),
        }
    }

    #[cfg(test)]
    pub fn with(collector_url: &str, state_directory: &std::path::Path) -> Exporter {
        Exporter {
            collector_url: collector_url.to_string(),
            state_directory: state_directory.to_path_buf(),
        }
    }

    /// Starts sending `(path, body)` requests in order, unless a recent
    /// failure is still backing off.
    fn send_requests(&self, requests: Vec<(&'static str, Value)>) -> Result<Pending, ExportError> {
        if self.is_backing_off() {
            return Err(ExportError::BackingOff);
        }

        let (sender, receiver) = mpsc::channel();
        let base = self.collector_url.clone();
        std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(EXPORT_BUDGET))
                .build()
                .into();

            let mut result = Ok(());
            for (path, body) in requests {
                let url = format!("{base}{path}");
                let response = agent
                    .post(&url)
                    .header("content-type", "application/json")
                    .send(body.to_string());
                if let Err(source) = response {
                    result = Err(ExportError::Request {
                        url,
                        source: Box::new(source),
                    });
                    break;
                }
            }
            let _ = sender.send(result);
        });

        Ok(Pending {
            receiver,
            sent_at: Instant::now(),
        })
    }

    /// Waits for requests until `EXPORT_BUDGET` after they were sent, then
    /// records the outcome.
    fn finish_requests(&self, pending: Pending) -> Result<(), ExportError> {
        let remaining = EXPORT_BUDGET.saturating_sub(pending.sent_at.elapsed());
        let result = pending
            .receiver
            .recv_timeout(remaining)
            .unwrap_or(Err(ExportError::Timeout(EXPORT_BUDGET)));

        if result.is_err() {
            self.mark_unreachable();
        }
        result
    }

    fn is_backing_off(&self) -> bool {
        let until = std::fs::read_to_string(self.state_directory.join(UNREACHABLE_UNTIL_FILE))
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok());
        until.is_some_and(|until| unix_seconds() < until)
    }

    fn mark_unreachable(&self) {
        let until = unix_seconds() + UNREACHABLE_BACKOFF.as_secs();
        let _ = std::fs::create_dir_all(&self.state_directory);
        let _ = std::fs::write(
            self.state_directory.join(UNREACHABLE_UNTIL_FILE),
            until.to_string(),
        );
    }

    /// Exports dropped since the last one that got through.
    fn dropped_count(&self) -> u64 {
        std::fs::read_to_string(self.state_directory.join(DROPPED_FILE))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Records that this run's export was dropped. Concurrent runs may lose
    /// an increment; the count is a health signal, not an audit.
    fn record_one_drop(&self) {
        let dropped = self.dropped_count() + 1;
        let _ = std::fs::create_dir_all(&self.state_directory);
        let _ = std::fs::write(self.state_directory.join(DROPPED_FILE), dropped.to_string());
    }

    /// The dropped count was delivered.
    fn clear_delivered_drops(&self, delivered: u64) {
        let remaining = self.dropped_count().saturating_sub(delivered);
        let _ = std::fs::write(
            self.state_directory.join(DROPPED_FILE),
            remaining.to_string(),
        );
    }
}

impl Telemetry for Exporter {
    type Pending = Pending;
    type Error = ExportError;

    fn send(&self, batch: Batch) -> Result<Pending, ExportError> {
        let mut requests = Vec::new();
        if let Some(span) = &batch.span {
            requests.push((TRACES_PATH, otlp_json::trace_request(&batch.resource, span)));
        }
        if !batch.metrics.is_empty() {
            requests.push((
                METRICS_PATH,
                otlp_json::metrics_request(&batch.resource, &batch.metrics),
            ));
        }
        self.send_requests(requests)
    }

    fn finish(&self, pending: Pending) -> Result<(), ExportError> {
        self.finish_requests(pending)
    }

    fn dropped(&self) -> u64 {
        self.dropped_count()
    }

    fn record_drop(&self) {
        self.record_one_drop();
    }

    fn clear_drops(&self, delivered: u64) {
        self.clear_delivered_drops(delivered);
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod test;
