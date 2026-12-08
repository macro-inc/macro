use std::collections::HashSet;
use std::sync::Mutex;

use super::*;

fn record(
    pk: &str,
    sk: &str,
    entity_type: &str,
    created_at: u64,
    last_ping: Option<u64>,
) -> ConnectionRecord {
    ConnectionRecord {
        key: ConnectionKey {
            pk: pk.to_owned(),
            sk: sk.to_owned(),
        },
        entity_type: entity_type.to_owned(),
        created_at,
        last_ping,
    }
}

struct FakeStore {
    pages: Vec<(Vec<ConnectionRecord>, usize)>,
    fail_delete_sks: HashSet<String>,
    deleted: Mutex<Vec<ConnectionKey>>,
}

impl FakeStore {
    fn new(pages: Vec<(Vec<ConnectionRecord>, usize)>) -> Self {
        Self {
            pages,
            fail_delete_sks: HashSet::new(),
            deleted: Mutex::new(Vec::new()),
        }
    }

    fn with_delete_failures(mut self, sks: impl IntoIterator<Item = &'static str>) -> Self {
        self.fail_delete_sks = sks.into_iter().map(str::to_owned).collect();
        self
    }

    fn deleted_keys(&self) -> Vec<ConnectionKey> {
        self.deleted.lock().expect("lock deleted").clone()
    }
}

impl ConnectionStore for FakeStore {
    type Cursor = usize;

    async fn scan_page(
        &self,
        cursor: Option<Self::Cursor>,
    ) -> anyhow::Result<ScanPage<Self::Cursor>> {
        let index = cursor.unwrap_or(0);
        let (records, skipped_items) = self
            .pages
            .get(index)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), 0));
        let next_cursor = if index + 1 < self.pages.len() {
            Some(index + 1)
        } else {
            None
        };

        Ok(ScanPage {
            records,
            skipped_items,
            next_cursor,
        })
    }

    async fn delete_connection(&self, key: &ConnectionKey) -> anyhow::Result<()> {
        if self.fail_delete_sks.contains(&key.sk) {
            anyhow::bail!("simulated delete failure for {}", key.sk);
        }
        self.deleted.lock().expect("lock deleted").push(key.clone());
        Ok(())
    }
}

#[test]
fn staleness_classification_matches_service_threshold_and_clock_skew() {
    let pinged = record("#doc#1", "c1", "document", 1_000_000, Some(1_000_500));
    assert!(!pinged.is_stale_at(1_000_000, 60_000));
    assert!(!pinged.is_stale_at(1_060_499, 60_000));
    assert!(pinged.is_stale_at(1_060_500, 60_000));

    let never_pinged = record("#user#1", "c2", "user", 1_000_000, None);
    assert!(!never_pinged.is_stale_at(999_000, 60_000));
    assert!(!never_pinged.is_stale_at(1_059_999, 60_000));
    assert!(never_pinged.is_stale_at(1_060_000, 60_000));

    let missing_timestamps = record("#unknown#1", "c3", "unknown", 0, None);
    assert!(missing_timestamps.is_stale_at(60_000, 60_000));
}

#[tokio::test]
async fn scan_follows_all_pages_including_empty_pages_and_sorts_counts_deterministically() {
    let store = FakeStore::new(vec![
        (
            vec![
                record("#doc#1", "stale-doc-1", "document", 100, None),
                record("#doc#2", "fresh-doc", "document", 100, Some(999_500)),
            ],
            1,
        ),
        (vec![], 2),
        (
            vec![
                record("#user#1", "stale-user-1", "user", 100, Some(900_000)),
                record("#channel#1", "stale-chan-1", "channel", 100, None),
                record("#doc#3", "stale-doc-2", "document", 100, None),
            ],
            0,
        ),
    ]);

    let summary = scan_stale_connections(&store, 1_000_000, 60_000)
        .await
        .expect("scan succeeds");

    assert_eq!(summary.total_connections, 5);
    assert_eq!(summary.stale_count(), 4);
    assert_eq!(summary.skipped_items, 3);
    assert_eq!(
        summary.stale_by_entity_type,
        vec![
            EntityTypeCount {
                entity_type: "document".to_owned(),
                stale_connections: 2,
            },
            EntityTypeCount {
                entity_type: "channel".to_owned(),
                stale_connections: 1,
            },
            EntityTypeCount {
                entity_type: "user".to_owned(),
                stale_connections: 1,
            },
        ]
    );
    assert_eq!(
        summary
            .stale_keys
            .iter()
            .map(|key| key.sk.as_str())
            .collect::<Vec<_>>(),
        vec!["stale-doc-1", "stale-user-1", "stale-chan-1", "stale-doc-2"]
    );
}

#[tokio::test]
async fn delete_continues_after_individual_errors_and_reports_exact_counts() {
    let store = FakeStore::new(vec![(
        vec![
            record("#doc#1", "c1", "document", 0, None),
            record("#doc#2", "c2", "document", 0, None),
            record("#doc#3", "c3", "document", 0, None),
        ],
        0,
    )])
    .with_delete_failures(["c2"]);

    let summary = scan_stale_connections(&store, 1_000_000, 60_000)
        .await
        .expect("scan succeeds");
    assert_eq!(summary.stale_count(), 3);

    let mut progress_calls = Vec::new();
    let mut error_sks = Vec::new();
    let delete_stats = delete_stale_connections(&store, &summary.stale_keys, |event| match event {
        DeleteEvent::Progress { deleted, total } => progress_calls.push((deleted, total)),
        DeleteEvent::Failed { key, .. } => error_sks.push(key.sk.clone()),
    })
    .await;

    let scanned_at = DateTime::from_timestamp_millis(1_000_000).expect("timestamp");
    let report = CleanupReport::from_scan(
        CleanupRequest {
            environment: Environment::Local,
            table: "connection-gateway-table".to_owned(),
            mode: Mode::Execute,
            timeout_ms: 60_000,
            scanned_at,
        },
        summary,
        delete_stats,
    );

    assert_eq!(report.deleted_connections, 2);
    assert_eq!(report.failed_deletions, 1);
    assert_eq!(progress_calls, vec![(1, 3), (2, 3)]);
    assert_eq!(error_sks, vec!["c2"]);
    assert_eq!(
        store
            .deleted_keys()
            .into_iter()
            .map(|key| key.sk)
            .collect::<Vec<_>>(),
        vec!["c1", "c3"]
    );
}
