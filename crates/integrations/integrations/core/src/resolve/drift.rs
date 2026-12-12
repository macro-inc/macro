//! Catalog drift: a held connection none of whose source apps has a row,
//! and whose store records no integration. The seed covers every held
//! connection, and only a legacy product's rows were deleted (its
//! connections' stores record its integration), so drift is a bug in the catalog, not a path: the connection does not
//! count, and the log tells an operator which row is missing (the
//! runbook's "A connection with no row").
//!
//! One warning per source app per process per hour, carrying how many
//! resolutions met it since the last one. Never a user id.

use crate::source::{SourceConnection, SourceId};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[cfg(test)]
mod test;

/// How often one source app's drift is logged.
const LOG_EVERY: Duration = Duration::from_secs(60 * 60);

/// Resolutions that met one source app's drift since it was last logged.
#[derive(Default)]
struct Seen {
    logged: Option<Instant>,
    resolutions: u64,
}

/// The drift met so far, by source and source app.
#[derive(Default)]
struct DriftLog {
    seen: Mutex<HashMap<(SourceId, String), Seen>>,
}

impl DriftLog {
    /// Count one resolution of `source`'s `source_app` at `now`; the count
    /// to log when it is time to log it.
    fn record(&self, source: SourceId, source_app: &str, now: Instant) -> Option<u64> {
        let mut seen = self
            .seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entry = seen.entry((source, source_app.to_owned())).or_default();
        entry.resolutions += 1;
        if entry
            .logged
            .is_some_and(|at| now.duration_since(at) < LOG_EVERY)
        {
            return None;
        }
        let resolutions = entry.resolutions;
        *entry = Seen {
            logged: Some(now),
            resolutions: 0,
        };
        Some(resolutions)
    }
}

static DRIFT: LazyLock<DriftLog> = LazyLock::new(DriftLog::default);

/// Note a connection held at `source` that counted for nothing.
pub(super) fn note<Server>(source: SourceId, connection: &SourceConnection<Server>) {
    let source_app = connection
        .apps
        .first()
        .map_or_else(|| "<none>".to_owned(), ToString::to_string);
    let Some(resolutions) = DRIFT.record(source, &source_app, Instant::now()) else {
        return;
    };
    tracing::warn!(
        source = %source,
        source_app = %source_app,
        connection = %connection.id,
        resolutions,
        "catalog drift: a held connection's source app has no integrations row; it does not count"
    );
}
