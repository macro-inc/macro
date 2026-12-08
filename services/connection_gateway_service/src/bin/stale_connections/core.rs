#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::future::Future;

use chrono::{DateTime, Utc};
use macro_env::Environment;
use serde::{Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    DryRun,
    Execute,
}

/// Primary key of a connection row (`PK`, `SK`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectionKey {
    pub(crate) pk: String,
    pub(crate) sk: String,
}

/// Decoded connection fields required to classify staleness and summarize rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectionRecord {
    pub(crate) key: ConnectionKey,
    pub(crate) entity_type: String,
    pub(crate) created_at: u64,
    pub(crate) last_ping: Option<u64>,
}

impl ConnectionRecord {
    pub(crate) fn last_activity_ms(&self) -> u64 {
        self.last_ping.unwrap_or(self.created_at)
    }

    /// Matches `StoredConnectionEntity::is_active_at`: a row is active while
    /// `now_ms.saturating_sub(last_seen) < timeout_ms`, so it becomes stale
    /// once elapsed time reaches `timeout_ms`.
    pub(crate) fn is_stale_at(&self, now_ms: u64, timeout_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_activity_ms()) >= timeout_ms
    }
}

/// One page returned by scanning the connection store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScanPage<C> {
    pub(crate) records: Vec<ConnectionRecord>,
    pub(crate) skipped_items: usize,
    pub(crate) next_cursor: Option<C>,
}

/// Outbound port for scanning and deleting connection rows.
pub(crate) trait ConnectionStore: Send + Sync {
    type Cursor: Send;

    fn scan_page(
        &self,
        cursor: Option<Self::Cursor>,
    ) -> impl Future<Output = anyhow::Result<ScanPage<Self::Cursor>>> + Send;

    fn delete_connection(
        &self,
        key: &ConnectionKey,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct EntityTypeCount {
    pub(crate) entity_type: String,
    pub(crate) stale_connections: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScanSummary {
    pub(crate) total_connections: usize,
    pub(crate) skipped_items: usize,
    pub(crate) stale_by_entity_type: Vec<EntityTypeCount>,
    pub(crate) stale_keys: Vec<ConnectionKey>,
}

impl ScanSummary {
    pub(crate) fn stale_count(&self) -> usize {
        self.stale_keys.len()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeleteStats {
    pub(crate) deleted_connections: usize,
    pub(crate) failed_deletions: usize,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CleanupReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) table: String,
    pub(crate) mode: Mode,
    pub(crate) timeout_ms: u64,
    pub(crate) scanned_at: DateTime<Utc>,
    pub(crate) total_connections: usize,
    pub(crate) stale_connections: usize,
    pub(crate) skipped_items: usize,
    pub(crate) stale_by_entity_type: Vec<EntityTypeCount>,
    pub(crate) deleted_connections: usize,
    pub(crate) failed_deletions: usize,
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

pub(crate) struct CleanupRequest {
    pub(crate) environment: Environment,
    pub(crate) table: String,
    pub(crate) mode: Mode,
    pub(crate) timeout_ms: u64,
    pub(crate) scanned_at: DateTime<Utc>,
}

pub(crate) async fn scan_stale_connections<S: ConnectionStore>(
    store: &S,
    now_ms: u64,
    timeout_ms: u64,
) -> anyhow::Result<ScanSummary> {
    let mut total_connections = 0usize;
    let mut skipped_items = 0usize;
    let mut stale_counts: HashMap<String, usize> = HashMap::new();
    let mut stale_keys = Vec::new();
    let mut cursor = None;

    loop {
        let page = store.scan_page(cursor).await?;
        skipped_items += page.skipped_items;

        for record in page.records {
            total_connections += 1;
            if record.is_stale_at(now_ms, timeout_ms) {
                *stale_counts.entry(record.entity_type).or_insert(0) += 1;
                stale_keys.push(record.key);
            }
        }

        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }

    let mut stale_by_entity_type: Vec<EntityTypeCount> = stale_counts
        .into_iter()
        .map(|(entity_type, stale_connections)| EntityTypeCount {
            entity_type,
            stale_connections,
        })
        .collect();
    stale_by_entity_type.sort_by(|left, right| {
        right
            .stale_connections
            .cmp(&left.stale_connections)
            .then_with(|| left.entity_type.cmp(&right.entity_type))
    });

    Ok(ScanSummary {
        total_connections,
        skipped_items,
        stale_by_entity_type,
        stale_keys,
    })
}

pub(crate) enum DeleteEvent<'a> {
    Progress {
        deleted: usize,
        total: usize,
    },
    Failed {
        key: &'a ConnectionKey,
        error: &'a anyhow::Error,
    },
}

pub(crate) async fn delete_stale_connections<S: ConnectionStore>(
    store: &S,
    keys: &[ConnectionKey],
    mut on_event: impl FnMut(DeleteEvent<'_>),
) -> DeleteStats {
    let mut stats = DeleteStats::default();

    for key in keys {
        match store.delete_connection(key).await {
            Ok(()) => {
                stats.deleted_connections += 1;
                on_event(DeleteEvent::Progress {
                    deleted: stats.deleted_connections,
                    total: keys.len(),
                });
            }
            Err(error) => {
                stats.failed_deletions += 1;
                on_event(DeleteEvent::Failed { key, error: &error });
            }
        }
    }

    stats
}

impl CleanupReport {
    pub(crate) fn from_scan(
        request: CleanupRequest,
        summary: ScanSummary,
        delete_stats: DeleteStats,
    ) -> Self {
        Self {
            environment: request.environment,
            table: request.table,
            mode: request.mode,
            timeout_ms: request.timeout_ms,
            scanned_at: request.scanned_at,
            total_connections: summary.total_connections,
            stale_connections: summary.stale_count(),
            skipped_items: summary.skipped_items,
            stale_by_entity_type: summary.stale_by_entity_type,
            deleted_connections: delete_stats.deleted_connections,
            failed_deletions: delete_stats.failed_deletions,
        }
    }
}
