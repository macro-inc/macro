//! Sending the run's span and metrics with the OpenTelemetry SDK
//! (OTLP/HTTP protobuf) without ever slowing or breaking the command.
//!
//! Each batch is exported on a helper thread through mj's own blocking ureq
//! client, so there is no async runtime. mj waits for it only until
//! [`EXPORT_BUDGET`] after it started: the SDK's own shutdown timeouts don't
//! bound a metric export, so the deadline is mj's. A failure counts as a
//! dropped export and backs off for a while, so a machine that can't reach the
//! collector pays the deadline once, not on every command. The next export
//! that gets through reports how many were dropped.
//!
//! Metrics go through a manual reader with delta temporality, collected once
//! per batch: each run reports only its own contribution. The SDK records no
//! exemplars, so a run is found from a metric by searching traces for its
//! `mj.name` and time.

mod http_client;
mod sdk;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use local_telemetry_config::unix_seconds;

use crate::core::measurement::Telemetry;
use crate::core::report::Batch;
use crate::outbound::config::{Collector, Settings};

/// How long an export may delay the command's exit. The collector is a
/// remote HTTPS endpoint: a new connection costs a TLS handshake (about
/// 100 ms from the devbox), and a build longer than the keep-alive pays it
/// again at the end.
pub const EXPORT_BUDGET: Duration = Duration::from_millis(500);
/// How long to skip exporting after a failure.
const UNREACHABLE_BACKOFF: Duration = Duration::from_secs(300);

const UNREACHABLE_UNTIL_FILE: &str = "unreachable-until";
const DROPPED_FILE: &str = "dropped-exports";
/// Written when the collector refused the token; the next run fetches a new
/// one (see `outbound::config`).
pub const TOKEN_REJECTED_FILE: &str = "token-rejected";

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("the collector failed recently; skipping until the backoff ends")]
    BackingOff,
    #[error("no answer within {0:?}")]
    Timeout(Duration),
    #[error("cannot start export thread: {0}")]
    Spawn(std::io::Error),
    #[error("export failed: {0}")]
    Failed(#[from] sdk::SdkError),
}

/// Telemetry to the configured collector, or nowhere.
pub enum Exporter {
    Off,
    On(Otlp),
}

impl Exporter {
    pub fn new(settings: &Settings) -> Exporter {
        match &settings.collector {
            Collector::Off => Exporter::Off,
            Collector::On {
                endpoint,
                token,
                traces,
            } => Exporter::On(Otlp {
                target: sdk::Target::new(endpoint, token.as_ref(), *traces),
                state_directory: settings.state_directory.clone(),
            }),
        }
    }
}

pub struct Otlp {
    target: sdk::Target,
    state_directory: PathBuf,
}

/// An export in flight on a helper thread; `None` when telemetry is off.
pub struct Pending(Option<InFlight>);

struct InFlight {
    receiver: mpsc::Receiver<Result<(), sdk::SdkError>>,
    sent_at: Instant,
}

impl Otlp {
    #[cfg(test)]
    pub fn with(target: sdk::Target, state_directory: &std::path::Path) -> Otlp {
        Otlp {
            target,
            state_directory: state_directory.to_path_buf(),
        }
    }

    /// Starts exporting `batch`, unless a recent failure is still backing off.
    fn start(&self, batch: Batch) -> Result<InFlight, ExportError> {
        if self.is_backing_off() {
            return Err(ExportError::BackingOff);
        }

        let (sender, receiver) = mpsc::channel();
        let target = self.target.clone();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = sender.send(sdk::export(&target, batch));
            })
            .map_err(ExportError::Spawn)?;

        Ok(InFlight {
            receiver,
            sent_at: Instant::now(),
        })
    }

    /// Waits for the export until `EXPORT_BUDGET` after it started, then
    /// records the outcome.
    fn wait(&self, in_flight: InFlight) -> Result<(), ExportError> {
        let remaining = EXPORT_BUDGET.saturating_sub(in_flight.sent_at.elapsed());
        let result = match in_flight.receiver.recv_timeout(remaining) {
            Ok(result) => result.map_err(ExportError::from),
            Err(_) => Err(ExportError::Timeout(EXPORT_BUDGET)),
        };

        if result.is_err() {
            self.mark_unreachable();
            if self.target.token_rejected() {
                let _ = std::fs::write(self.state_directory.join(TOKEN_REJECTED_FILE), "");
            }
        }
        result
    }

    fn is_backing_off(&self) -> bool {
        let until = std::fs::read_to_string(self.state_directory.join(UNREACHABLE_UNTIL_FILE))
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok());
        until.is_some_and(|until| unix_seconds(SystemTime::now()) < until)
    }

    fn mark_unreachable(&self) {
        let until = unix_seconds(SystemTime::now()) + UNREACHABLE_BACKOFF.as_secs();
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
        match self {
            Exporter::Off => Ok(Pending(None)),
            Exporter::On(otlp) => otlp.start(batch).map(|in_flight| Pending(Some(in_flight))),
        }
    }

    fn finish(&self, pending: Pending) -> Result<(), ExportError> {
        match (self, pending) {
            (Exporter::On(otlp), Pending(Some(in_flight))) => otlp.wait(in_flight),
            (Exporter::Off | Exporter::On(_), Pending(None))
            | (Exporter::Off, Pending(Some(_))) => Ok(()),
        }
    }

    fn dropped(&self) -> u64 {
        match self {
            Exporter::Off => 0,
            Exporter::On(otlp) => otlp.dropped_count(),
        }
    }

    fn record_drop(&self) {
        if let Exporter::On(otlp) = self {
            otlp.record_one_drop();
        }
    }

    fn clear_drops(&self, delivered: u64) {
        if let Exporter::On(otlp) = self {
            otlp.clear_delivered_drops(delivered);
        }
    }
}

#[cfg(test)]
mod test;
