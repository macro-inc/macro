//! Sending telemetry without ever slowing or breaking the command.
//!
//! Requests go out on a helper thread and mj waits for them only until a
//! deadline; a request still resolving or connecting then is abandoned (the
//! process exits under it). A failure counts as a dropped export and marks
//! the collector unreachable for a while, so machines off the tailnet (CI,
//! other people's laptops) pay the timeout once, not on every command. The
//! next export that gets through reports how many were dropped.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// The devbox's OpenTelemetry collector (the `lgtm` compose service), over
/// the tailnet.
pub const COLLECTOR_URL: &str = "http://wolf-macro-google:4318";
/// Points mj at another collector, e.g. `http://localhost:4318`.
pub const COLLECTOR_URL_OVERRIDE_ENV: &str = "OVERRIDE_MJ_COLLECTOR_URL";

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
    pub fn new(env: impl Fn(&str) -> Option<String>) -> Exporter {
        let collector_url = env(COLLECTOR_URL_OVERRIDE_ENV)
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| COLLECTOR_URL.to_string());

        Exporter {
            collector_url: collector_url.trim_end_matches('/').to_string(),
            state_directory: state_directory(&env),
        }
    }

    #[cfg(test)]
    pub fn with(collector_url: &str, state_directory: &Path) -> Exporter {
        Exporter {
            collector_url: collector_url.to_string(),
            state_directory: state_directory.to_path_buf(),
        }
    }

    /// Starts sending `(path, body)` requests in order, unless a recent
    /// failure is still backing off.
    pub fn send(&self, requests: Vec<(&'static str, Value)>) -> Result<Pending, ExportError> {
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
    pub fn finish(&self, pending: Pending) -> Result<(), ExportError> {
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
    pub fn dropped(&self) -> u64 {
        std::fs::read_to_string(self.state_directory.join(DROPPED_FILE))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Records that this run's export was dropped. Concurrent runs may lose
    /// an increment; the count is a health signal, not an audit.
    pub fn record_drop(&self) {
        let dropped = self.dropped() + 1;
        let _ = std::fs::create_dir_all(&self.state_directory);
        let _ = std::fs::write(self.state_directory.join(DROPPED_FILE), dropped.to_string());
    }

    /// The dropped count was delivered.
    pub fn clear_drops(&self, delivered: u64) {
        let remaining = self.dropped().saturating_sub(delivered);
        let _ = std::fs::write(
            self.state_directory.join(DROPPED_FILE),
            remaining.to_string(),
        );
    }
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// `$XDG_STATE_HOME/mj`, else `~/.local/state/mj`, else the temp directory.
fn state_directory(env: &impl Fn(&str) -> Option<String>) -> PathBuf {
    let state_home = env("XDG_STATE_HOME")
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|home| Path::new(&home).join(".local").join("state")))
        .unwrap_or_else(std::env::temp_dir);
    state_home.join("mj")
}
