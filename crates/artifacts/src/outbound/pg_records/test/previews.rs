//! The preview queue and the newest version pictured.

use chrono::{DateTime, Duration, TimeZone, Utc};

use crate::domain::preview::ports::PreviewStore;

use super::*;

fn at(minutes: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap() + Duration::minutes(minutes)
}

async fn artifact(pool: &PgPool, document_id: &str) -> PgArtifactRecords {
    let records = PgArtifactRecords::new(pool.clone());
    artifact_document(pool, document_id).await;
    records.insert(document_id, None).await.unwrap();
    records
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_requested_render_is_claimed_once_when_due(pool: PgPool) {
    let records = artifact(&pool, DOCUMENT).await;
    records.request(DOCUMENT, at(1)).await.unwrap();

    assert!(records.claim_due(at(0), at(2), 5).await.unwrap().is_empty());
    let claimed = records.claim_due(at(1), at(3), 5).await.unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].document_id, DOCUMENT);
    assert_eq!(claimed[0].attempts, 1);
    assert_eq!(claimed[0].lease_until, at(3));
    // Leased: not due again until the lease lapses.
    assert!(records.claim_due(at(2), at(4), 5).await.unwrap().is_empty());
    assert_eq!(
        records.claim_due(at(3), at(5), 5).await.unwrap()[0].attempts,
        2
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_render_keeps_the_newest_version_and_a_save_during_it_asks_again(pool: PgPool) {
    let records = artifact(&pool, DOCUMENT).await;
    records.request(DOCUMENT, at(0)).await.unwrap();
    let first = records.claim_due(at(0), at(2), 5).await.unwrap().remove(0);
    // A save while it renders.
    records.request(DOCUMENT, at(1)).await.unwrap();
    records.rendered(&first, 2, at(1)).await.unwrap();
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), Some(2));

    let second = records.claim_due(at(1), at(3), 5).await.unwrap().remove(0);
    assert_eq!(second.attempts, 1);
    // A slower render of an older version never replaces a newer picture.
    records.rendered(&second, 1, at(2)).await.unwrap();
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), Some(2));
    assert!(
        records
            .claim_due(at(10), at(12), 5)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reader_asks_again_once_a_day_after_the_last_render(pool: PgPool) {
    let records = artifact(&pool, DOCUMENT).await;
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), None);
    // Never rendered: asked at once, and not twice.
    assert!(
        records
            .request_if_stale(DOCUMENT, at(0), at(-1440))
            .await
            .unwrap()
    );
    assert!(
        !records
            .request_if_stale(DOCUMENT, at(0), at(-1440))
            .await
            .unwrap()
    );

    let due = records.claim_due(at(0), at(2), 5).await.unwrap().remove(0);
    records.gave_up(&due, at(1)).await.unwrap();
    assert!(
        records
            .claim_due(at(10), at(12), 5)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        !records
            .request_if_stale(DOCUMENT, at(2), at(0))
            .await
            .unwrap()
    );
    assert!(
        records
            .request_if_stale(DOCUMENT, at(2), at(2))
            .await
            .unwrap()
    );
}
