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

/// A shared read withdrawn after a render may still be in its picture: the
/// picture is not served until a new render, which the next reader asks for.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_shared_read_withdrawn_after_a_render_hides_the_picture_until_the_next(pool: PgPool) {
    let records = artifact(&pool, DOCUMENT).await;
    records.request(DOCUMENT, at(0)).await.unwrap();
    let due = records.claim_due(at(0), at(2), 5).await.unwrap().remove(0);
    records.rendered(&due, 1, at(1)).await.unwrap();
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), Some(1));

    sqlx::query!(
        r#"
        INSERT INTO artifact_grants
            (id, document_id, name, kind, target_id, database_id, config,
             approved_by, approved_at, revoked_at, revoked_reason)
        VALUES ($1, $2, 'quotas', 'shared_read', $3, $4, '{}', 'macro|ava@example.com',
                $5, $6, 'replaced')
        "#,
        uuid::Uuid::now_v7(),
        DOCUMENT,
        uuid::Uuid::now_v7(),
        uuid::Uuid::now_v7(),
        at(0),
        at(30),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), None);
    assert!(
        records
            .request_if_stale(DOCUMENT, at(31), at(-1440))
            .await
            .unwrap()
    );
    // A render finishing within its lease of the withdrawal may have read
    // the rows before it; one after that has not.
    let again = records
        .claim_due(at(31), at(33), 5)
        .await
        .unwrap()
        .remove(0);
    records.rendered(&again, 1, at(31)).await.unwrap();
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), None);
    records.request(DOCUMENT, at(40)).await.unwrap();
    let last = records
        .claim_due(at(40), at(42), 5)
        .await
        .unwrap()
        .remove(0);
    records.rendered(&last, 1, at(41)).await.unwrap();
    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), Some(1));
}

/// A render that keeps failing after a shared read was withdrawn is not
/// asked for again on every view: the picture stays hidden, and the next
/// render waits a day like any other.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failing_render_after_a_withdrawal_is_asked_for_once_a_day(pool: PgPool) {
    let records = artifact(&pool, DOCUMENT).await;
    records.request(DOCUMENT, at(0)).await.unwrap();
    let due = records.claim_due(at(0), at(2), 5).await.unwrap().remove(0);
    records.rendered(&due, 1, at(1)).await.unwrap();
    sqlx::query!(
        r#"
        INSERT INTO artifact_grants
            (id, document_id, name, kind, target_id, database_id, config,
             approved_by, approved_at, revoked_at, revoked_reason)
        VALUES ($1, $2, 'quotas', 'shared_read', $3, $4, '{}', 'macro|ava@example.com',
                $5, $6, 'replaced')
        "#,
        uuid::Uuid::now_v7(),
        DOCUMENT,
        uuid::Uuid::now_v7(),
        uuid::Uuid::now_v7(),
        at(0),
        at(30),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        records
            .request_if_stale(DOCUMENT, at(31), at(-1440))
            .await
            .unwrap()
    );
    let failing = records
        .claim_due(at(31), at(33), 5)
        .await
        .unwrap()
        .remove(0);
    records.gave_up(&failing, at(40)).await.unwrap();

    assert_eq!(records.preview_version(DOCUMENT).await.unwrap(), None);
    assert!(
        !records
            .request_if_stale(DOCUMENT, at(41), at(-1440))
            .await
            .unwrap()
    );
    assert!(
        records
            .request_if_stale(DOCUMENT, at(41), at(41))
            .await
            .unwrap()
    );
}
