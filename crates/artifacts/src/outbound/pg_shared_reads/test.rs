use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-0000000000a1";
const SALES: Uuid = Uuid::from_u128(0xdb01);
const QUERY: Uuid = Uuid::from_u128(0x51);

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
}

async fn artifact_document(pool: &PgPool) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Board', 'macro|ava@example.com', 'artifact')"#,
        DOCUMENT,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn grant(name: &str, frozen: bool) -> SharedReadGrant {
    SharedReadGrant {
        id: Uuid::now_v7(),
        document_id: DOCUMENT.to_owned(),
        name: name.to_owned(),
        saved_query: QUERY,
        database_id: SALES,
        config: GrantConfig { frozen },
        approved_by: MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap(),
        team_id: None,
        approved_at: now(),
    }
}

fn stored(rows: u64) -> StoredAnswer {
    StoredAnswer {
        answer: Answer {
            result: serde_json::json!({ "rowCount": rows }),
            row_count: rows,
        },
        refreshed_at: now(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approving_again_replaces_the_live_grant_and_keeps_the_old_row(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgSharedReads::new(pool.clone());
    let first = grant("quotas", false);
    store
        .approve(&first, &stored(6), Some(now()))
        .await
        .unwrap();
    let second = grant("quotas", true);
    store.approve(&second, &stored(9), None).await.unwrap();

    assert_eq!(store.live_grants(DOCUMENT).await.unwrap(), vec![second.clone()]);
    assert_eq!(store.answer(first.id).await.unwrap(), None);
    assert_eq!(store.answer(second.id).await.unwrap(), Some(stored(9)));
    let reasons = sqlx::query_scalar!(
        r#"SELECT revoked_reason FROM artifact_grants WHERE document_id = $1 ORDER BY approved_at, id"#,
        DOCUMENT,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(reasons, vec![Some("replaced".to_owned()), None]);

    assert!(
        store
            .revoke(second.id, RevokeReason::Revoked, now())
            .await
            .unwrap()
    );
    assert!(
        !store
            .revoke(second.id, RevokeReason::Revoked, now())
            .await
            .unwrap()
    );
    assert_eq!(store.live_grant(DOCUMENT, "quotas").await.unwrap(), None);
    assert_eq!(store.answer(second.id).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_due_read_is_leased_to_one_refresher_at_a_time(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgSharedReads::new(pool.clone());
    let read = grant("quotas", false);
    let later = now() + chrono::TimeDelta::hours(1);
    store.approve(&read, &stored(6), Some(later)).await.unwrap();

    assert!(store.claim_due(now(), now(), 10).await.unwrap().is_empty());
    let lease = later + chrono::TimeDelta::minutes(2);
    assert_eq!(
        store.claim_due(later, lease, 10).await.unwrap(),
        vec![read.clone()]
    );
    assert!(store.claim_due(later, lease, 10).await.unwrap().is_empty());

    let refreshed = StoredAnswer {
        refreshed_at: later,
        ..stored(7)
    };
    assert!(
        store
            .store_refresh(read.id, &refreshed, later + chrono::TimeDelta::hours(1))
            .await
            .unwrap()
    );
    assert_eq!(store.answer(read.id).await.unwrap(), Some(refreshed));
    // The lease is released with the refresh; the read is due again later.
    assert!(store.claim_due(later, lease, 10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_database_change_makes_its_kept_up_to_date_reads_due(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgSharedReads::new(pool.clone());
    let live = grant("quotas", false);
    let frozen = grant("snapshot", true);
    let later = now() + chrono::TimeDelta::hours(1);
    store.approve(&live, &stored(6), Some(later)).await.unwrap();
    store
        .approve(&frozen, &stored(6), Some(later))
        .await
        .unwrap();

    assert_eq!(store.database_changed(SALES, now()).await.unwrap(), 1);
    assert_eq!(store.database_changed(SALES, now()).await.unwrap(), 0);
    assert_eq!(
        store.database_changed(Uuid::nil(), now()).await.unwrap(),
        0
    );
    let lease = now() + chrono::TimeDelta::minutes(2);
    assert_eq!(store.claim_due(now(), lease, 10).await.unwrap(), vec![live]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_database_stops_its_reads_and_lists_no_artifacts(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgSharedReads::new(pool.clone());
    store
        .approve(&grant("quotas", false), &stored(6), Some(now()))
        .await
        .unwrap();
    store
        .approve(&grant("deals", true), &stored(2), Some(now()))
        .await
        .unwrap();

    assert_eq!(
        store.exposing(SALES).await.unwrap(),
        vec![ExposingArtifact {
            document_id: DOCUMENT.to_owned(),
            name: "Board".to_owned(),
            reads: vec!["deals".to_owned(), "quotas".to_owned()],
        }]
    );
    assert_eq!(store.database_deleted(SALES, now()).await.unwrap(), 2);
    assert!(store.live_grants(DOCUMENT).await.unwrap().is_empty());
    assert!(store.exposing(SALES).await.unwrap().is_empty());
    assert!(
        store
            .claim_due(now(), now(), 10)
            .await
            .unwrap()
            .is_empty()
    );
}
