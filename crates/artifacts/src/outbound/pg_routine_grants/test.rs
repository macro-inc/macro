use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use crate::domain::shared_reads::models::{Answer, GrantConfig, SharedReadGrant, StoredAnswer};
use crate::domain::shared_reads::ports::SharedReadStore;
use crate::outbound::pg_shared_reads::PgSharedReads;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-0000000000b2";
const ROUTINE: Uuid = Uuid::from_u128(0x7001);
const OTHER_ROUTINE: Uuid = Uuid::from_u128(0x7002);

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap()
}

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

async fn artifact_document(pool: &PgPool) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Feed', 'macro|ava@example.com', 'artifact')"#,
        DOCUMENT,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn grant(name: &str, routine_id: Uuid, revision: i64) -> RoutineGrant {
    RoutineGrant {
        id: Uuid::now_v7(),
        document_id: DOCUMENT.to_owned(),
        name: name.to_owned(),
        routine_id,
        config: RefreshConfig {
            gap_seconds: 300,
            revision,
        },
        approved_by: ava(),
        team_id: None,
        approved_at: now(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approving_again_replaces_the_live_grant_and_keeps_the_old_row(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgRoutineGrants::new(pool.clone());
    let first = grant("feed", ROUTINE, 1);
    store.approve(&first).await.unwrap();
    let second = grant("feed", OTHER_ROUTINE, 4);
    store.approve(&second).await.unwrap();

    assert_eq!(
        store.live_grant(DOCUMENT, "feed").await.unwrap(),
        Some(second.clone())
    );
    assert_eq!(store.live_grants(DOCUMENT).await.unwrap(), vec![second]);
    let reason = sqlx::query_scalar!(
        "SELECT revoked_reason FROM artifact_grants WHERE id = $1",
        first.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reason.as_deref(), Some("replaced"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn revoking_stops_a_grant_once(pool: PgPool) {
    artifact_document(&pool).await;
    let store = PgRoutineGrants::new(pool.clone());
    let live = grant("feed", ROUTINE, 1);
    store.approve(&live).await.unwrap();

    assert!(
        store
            .revoke(live.id, RoutineRevokeReason::Revoked, now())
            .await
            .unwrap()
    );
    assert!(
        !store
            .revoke(live.id, RoutineRevokeReason::Revoked, now())
            .await
            .unwrap()
    );
    assert_eq!(store.live_grant(DOCUMENT, "feed").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn routine_and_shared_read_grants_never_read_as_each_other(pool: PgPool) {
    artifact_document(&pool).await;
    let routines = PgRoutineGrants::new(pool.clone());
    let reads = PgSharedReads::new(pool.clone());
    routines.approve(&grant("feed", ROUTINE, 1)).await.unwrap();
    reads
        .approve(
            &SharedReadGrant {
                id: Uuid::now_v7(),
                document_id: DOCUMENT.to_owned(),
                name: "quotas".to_owned(),
                saved_query: Uuid::from_u128(0x51),
                database_id: Uuid::from_u128(0xdb01),
                config: GrantConfig {
                    frozen: false,
                    current_on_public_link: false,
                },
                approved_by: ava(),
                team_id: None,
                approved_at: now(),
            },
            &StoredAnswer {
                answer: Answer {
                    result: serde_json::json!({ "rowCount": 1 }),
                    row_count: 1,
                },
                refreshed_at: now(),
            },
            Some(now()),
        )
        .await
        .unwrap();

    let names: Vec<String> = routines
        .live_grants(DOCUMENT)
        .await
        .unwrap()
        .into_iter()
        .map(|grant| grant.name)
        .collect();
    assert_eq!(names, vec!["feed".to_owned()]);
    assert_eq!(reads.live_grant(DOCUMENT, "feed").await.unwrap(), None);
    assert_eq!(routines.live_grant(DOCUMENT, "quotas").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_grant_needs_a_routine_and_no_database(pool: PgPool) {
    artifact_document(&pool).await;
    let refused = sqlx::query!(
        r#"
        INSERT INTO artifact_grants
            (id, document_id, name, kind, target_id, database_id, config, approved_by, approved_at)
        VALUES ($1, $2, 'feed', 'routine', $3, $4, '{}', 'macro|ava@example.com', now())
        "#,
        Uuid::now_v7(),
        DOCUMENT,
        ROUTINE,
        Uuid::from_u128(0xdb01),
    )
    .execute(&pool)
    .await;
    assert!(refused.is_err());
}
