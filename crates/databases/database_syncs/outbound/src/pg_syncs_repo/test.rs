use std::time::Duration;

use databases_types::ColumnId;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::claims::slot_key;
use super::*;
use database_syncs_core::models::{GranolaField, SyncField, SyncedColumn};
use database_syncs_core::ports::WrittenRow;

const ALICE: &str = "macro|alice@syncs-repo.example.com";
const BOB: &str = "macro|bob@syncs-repo.example.com";
const LEASE: Duration = Duration::from_secs(600);

async fn insert_user(pool: &PgPool, user_id: &str) {
    let email = user_id.trim_start_matches("macro|");
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)"#,
        macro_user_id,
        email,
        format!("cus_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A database entity owned by `owner`, with one table.
async fn insert_database(pool: &PgPool, owner: &str) -> (DatabaseId, TableId) {
    let database = Uuid::now_v7();
    sqlx::query!(
        r#"WITH storage AS (INSERT INTO databases (id) VALUES ($1) RETURNING id)
           INSERT INTO database_entities (database_id, name, user_id) SELECT id, 'Meetings', $2 FROM storage"#,
        database,
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    let table = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO database_tables (id, database_id, name, position) VALUES ($1, $2, 'Meetings', 'a0')"#,
        table,
        database,
    )
    .execute(pool)
    .await
    .unwrap();
    (DatabaseId::from_uuid(database), TableId::from_uuid(table))
}

fn new_sync(
    database_id: DatabaseId,
    table_id: TableId,
    created_by: &'static str,
    source: SyncSource,
) -> NewSyncRecord {
    NewSyncRecord {
        id: Uuid::now_v7(),
        database_id,
        table_id,
        created_by: MacroUserIdStr::parse_from_str(created_by).unwrap(),
        source,
        columns: vec![SyncedColumn {
            field: SyncField::Granola {
                field: GranolaField::Title,
            },
            column: ColumnId::from_uuid(Uuid::from_u128(1)),
        }],
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sync_reads_back_as_stored_and_a_retried_insert_changes_nothing(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let new = new_sync(
        database,
        table,
        ALICE,
        SyncSource::NotionDataSource {
            data_source_id: NotionId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        },
    );

    repository.insert_sync(new.clone()).await.unwrap();
    repository
        .insert_sync(NewSyncRecord {
            columns: vec![],
            ..new.clone()
        })
        .await
        .unwrap();

    let stored = repository.sync(new.id).await.unwrap().unwrap();
    assert_eq!(
        stored,
        DatabaseSync {
            id: new.id,
            database_id: database,
            table_id: table,
            created_by: new.created_by.clone(),
            source: new.source.clone(),
            columns: new.columns.clone(),
            detached_columns: vec![],
            status: SyncStatus::Pending,
            last_synced_at: None,
            created_at: stored.created_at,
        }
    );
    assert_eq!(
        repository.database_syncs(database).await.unwrap(),
        vec![stored]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_claims_never_take_one_sync_and_a_stale_lease_cannot_finish(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();

    let first = repository.claim_due(LEASE).await.unwrap().unwrap();
    let second = repository.claim_due(LEASE).await.unwrap();
    let stale = repository
        .finish(
            new.id,
            Uuid::now_v7(),
            FinishedRun {
                columns: vec![],
                detached_columns: vec![],
                failure: None,
                read_complete: true,
                scan: SyncScan {
                    generation: 1,
                    clean: true,
                    cursor: None,
                },
                next_run_in: Duration::ZERO,
            },
        )
        .await
        .unwrap();
    let finished = repository
        .finish(
            new.id,
            first.lease,
            FinishedRun {
                columns: new.columns.clone(),
                detached_columns: vec![],
                failure: Some(SyncFailure::SourceNotFound),
                read_complete: true,
                scan: SyncScan {
                    generation: 1,
                    clean: true,
                    cursor: None,
                },
                next_run_in: Duration::from_secs(1800),
            },
        )
        .await
        .unwrap();

    assert_eq!(first.sync.id, new.id);
    assert_eq!(second, None);
    assert_eq!(stale, None);
    assert_eq!(
        finished,
        Some(SyncStatus::Failed {
            failure: SyncFailure::SourceNotFound
        })
    );
    assert_eq!(repository.claim_due(LEASE).await.unwrap(), None);
    assert_eq!(
        repository.sync(new.id).await.unwrap().unwrap().status,
        SyncStatus::Failed {
            failure: SyncFailure::SourceNotFound
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sync_marked_due_during_its_run_runs_again_after(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let claimed = repository.claim_due(LEASE).await.unwrap().unwrap();

    repository
        .mark_source_due(
            &MacroUserIdStr::parse_from_str(ALICE).unwrap(),
            SourceKind::GranolaMeetings,
        )
        .await
        .unwrap();
    let during = repository.claim_due(LEASE).await.unwrap();
    repository
        .finish(
            new.id,
            claimed.lease,
            FinishedRun {
                columns: new.columns.clone(),
                detached_columns: vec![],
                failure: None,
                read_complete: true,
                scan: SyncScan {
                    generation: 1,
                    clean: true,
                    cursor: None,
                },
                next_run_in: Duration::from_secs(1800),
            },
        )
        .await
        .unwrap();
    let after = repository.claim_due(LEASE).await.unwrap().unwrap();

    assert_eq!(during, None);
    assert_eq!(after.sync.id, new.id);
    assert_eq!(after.sync.status, SyncStatus::Synced);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_change_marks_due_only_its_creators_syncs_of_that_kind(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    insert_user(&pool, BOB).await;
    let (database, granola_table) = insert_database(&pool, ALICE).await;
    let (_, notion_table) = insert_database(&pool, ALICE).await;
    let (bob_database, bob_table) = insert_database(&pool, BOB).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice_granola = new_sync(database, granola_table, ALICE, SyncSource::GranolaMeetings);
    let alice_notion = new_sync(
        database,
        notion_table,
        ALICE,
        SyncSource::NotionDataSource {
            data_source_id: NotionId::parse("0123456789abcdef0123456789abcdef").unwrap(),
        },
    );
    let bob_granola = new_sync(bob_database, bob_table, BOB, SyncSource::GranolaMeetings);
    for sync in [&alice_granola, &alice_notion, &bob_granola] {
        repository.insert_sync(sync.clone()).await.unwrap();
    }
    sqlx::query!("UPDATE database_syncs SET due_at = now() + interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();

    repository
        .mark_source_due(
            &MacroUserIdStr::parse_from_str(ALICE).unwrap(),
            SourceKind::GranolaMeetings,
        )
        .await
        .unwrap();

    assert_eq!(
        repository.claim_due(LEASE).await.unwrap().unwrap().sync.id,
        alice_granola.id
    );
    assert_eq!(repository.claim_due(LEASE).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_are_reserved_then_recorded_and_go_with_the_table(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    let kickoff = RowId::from_uuid(Uuid::now_v7());
    let review = RowId::from_uuid(Uuid::now_v7());

    repository
        .reserve_rows(
            new.id,
            lease,
            &[
                ("note_kickoff".to_string(), kickoff),
                ("note_review".to_string(), review),
            ],
        )
        .await
        .unwrap();
    fenced_write(&pool, new.id, lease, &[written("note_kickoff", kickoff)]).await;
    let mut mappings = repository.row_mappings(new.id).await.unwrap();
    mappings.sort_by(|left, right| left.external_id.cmp(&right.external_id));

    assert_eq!(
        mappings,
        vec![
            RowMapping {
                external_id: "note_kickoff".to_string(),
                row_id: kickoff,
                fingerprint: Some([7; 32]),
                refused_at: None,
                revision: None,
                seen_generation: 0,
                deferred: false,
            },
            RowMapping {
                external_id: "note_review".to_string(),
                row_id: review,
                fingerprint: None,
                refused_at: None,
                revision: None,
                seen_generation: 0,
                deferred: false,
            },
        ]
    );

    repository
        .forget_rows(new.id, lease, &["note_review".to_string()])
        .await
        .unwrap();
    assert_eq!(repository.row_mappings(new.id).await.unwrap().len(), 1);

    sqlx::query!("DELETE FROM database_tables WHERE id = $1", table.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(repository.sync(new.id).await.unwrap(), None);
    assert!(repository.row_mappings(new.id).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_row_stays_reserved_until_recorded_and_the_run_reads_partial(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let claimed = repository.claim_due(LEASE).await.unwrap().unwrap();
    let lease = claimed.lease;
    let review = RowId::from_uuid(Uuid::now_v7());

    repository
        .reserve_rows(new.id, lease, &[("note_review".to_string(), review)])
        .await
        .unwrap();
    repository
        .park_rows(new.id, lease, &["note_review".to_string()])
        .await
        .unwrap();
    repository
        .reserve_rows(new.id, lease, &[("note_review".to_string(), review)])
        .await
        .unwrap();
    let mappings = repository.row_mappings(new.id).await.unwrap();
    assert_eq!(mappings.len(), 1);
    assert_eq!(mappings[0].fingerprint, None);
    assert!(
        mappings[0].refused_at.is_some(),
        "reserving again keeps the refusal"
    );

    fenced_write(&pool, new.id, lease, &[written("note_review", review)]).await;
    assert_eq!(
        repository.row_mappings(new.id).await.unwrap(),
        vec![RowMapping {
            external_id: "note_review".to_string(),
            row_id: review,
            fingerprint: Some([7; 32]),
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        }]
    );

    repository
        .finish(
            new.id,
            lease,
            FinishedRun {
                columns: new.columns.clone(),
                detached_columns: vec![],
                failure: None,
                read_complete: false,
                scan: SyncScan {
                    generation: 1,
                    clean: true,
                    cursor: Some("resume-here".to_string()),
                },
                next_run_in: Duration::ZERO,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        repository.sync(new.id).await.unwrap().unwrap().status,
        SyncStatus::Partial {
            skipped_rows: 0,
            read_complete: false
        }
    );
    let resumed = repository.claim_due(LEASE).await.unwrap().unwrap();
    assert_eq!(resumed.scan.cursor.as_deref(), Some("resume-here"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn row_writes_under_a_lease_the_run_lost_change_nothing(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    let review = RowId::from_uuid(Uuid::now_v7());
    repository
        .reserve_rows(new.id, lease, &[("note_review".to_string(), review)])
        .await
        .unwrap();
    let stale = Uuid::now_v7();
    let rows = |id: &str| vec![(id.to_string(), RowId::from_uuid(Uuid::now_v7()))];

    assert!(!fenced_write(&pool, new.id, stale, &[]).await);
    assert!(fenced_write(&pool, new.id, lease, &[]).await);
    assert!(
        !repository
            .reserve_rows(new.id, stale, &rows("note_kickoff"))
            .await
            .unwrap()
    );
    assert!(!fenced_write(&pool, new.id, stale, &[written("note_review", review)]).await);
    assert!(
        !repository
            .park_rows(new.id, stale, &["note_review".to_string()])
            .await
            .unwrap()
    );
    assert!(
        !repository
            .defer_rows(new.id, stale, &["note_review".to_string()])
            .await
            .unwrap()
    );
    assert!(
        !repository
            .settle_rows(new.id, stale, &[("note_review".to_string(), None)])
            .await
            .unwrap()
    );
    assert!(
        !repository
            .mark_seen(new.id, stale, 9, &["note_review".to_string()])
            .await
            .unwrap()
    );
    assert!(
        !repository
            .forget_rows(new.id, stale, &["note_review".to_string()])
            .await
            .unwrap()
    );
    assert_eq!(
        repository.row_mappings(new.id).await.unwrap(),
        vec![RowMapping {
            external_id: "note_review".to_string(),
            row_id: review,
            fingerprint: None,
            refused_at: None,
            revision: None,
            seen_generation: 0,
            deferred: false,
        }]
    );

    // A deleted sync fences its own run out too.
    assert!(repository.delete_sync(database, new.id).await.unwrap());
    assert!(!fenced_write(&pool, new.id, lease, &[]).await);
    assert!(
        !repository
            .reserve_rows(new.id, lease, &rows("note_kickoff"))
            .await
            .unwrap()
    );
}

/// What the databases service's fenced write does in its transaction:
/// whether the run held the lease, recording `rows` when it did.
async fn fenced_write(pool: &PgPool, sync_id: SyncId, lease: Uuid, rows: &[WrittenRow]) -> bool {
    sqlx::query_scalar!(
        r#"SELECT database_sync_fenced_write($1, $2, $3) AS "held!""#,
        sync_id,
        lease,
        crate::databases_tables::ledger_rows(rows),
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A row written with fingerprint `[7; 32]` and no source revision.
fn written(external_id: &str, row_id: RowId) -> WrittenRow {
    WrittenRow {
        external_id: external_id.to_string(),
        row_id,
        fingerprint: [7; 32],
        revision: None,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lease_that_ran_out_fences_the_run_like_a_lost_one(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let lease = repository
        .claim_due(Duration::from_secs(1))
        .await
        .unwrap()
        .unwrap()
        .lease;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let review = RowId::from_uuid(Uuid::now_v7());

    assert!(!fenced_write(&pool, new.id, lease, &[]).await);
    assert!(
        !repository
            .reserve_rows(new.id, lease, &[("note_review".to_string(), review)])
            .await
            .unwrap()
    );
    assert_eq!(
        repository
            .finish(
                new.id,
                lease,
                FinishedRun {
                    columns: new.columns.clone(),
                    detached_columns: vec![],
                    failure: None,
                    read_complete: true,
                    scan: SyncScan::default(),
                    next_run_in: Duration::ZERO,
                },
            )
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_keep_their_revision_and_the_scan_that_read_them_and_runs_keep_their_scan(
    pool: PgPool,
) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    sqlx::query!(
        "UPDATE database_syncs SET due_traceparent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'"
    )
    .execute(&pool)
    .await
    .unwrap();
    let claimed = repository.claim_due(LEASE).await.unwrap().unwrap();
    assert_eq!(
        claimed.scan,
        SyncScan {
            generation: 1,
            clean: true,
            cursor: None,
        }
    );
    assert!(claimed.traceparent.is_some());
    let edited = chrono::DateTime::parse_from_rfc3339("2026-11-06T09:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let kickoff = RowId::from_uuid(Uuid::now_v7());

    assert!(
        fenced_write(
            &pool,
            new.id,
            claimed.lease,
            &[WrittenRow {
                revision: Some(edited),
                ..written("note_kickoff", kickoff)
            }],
        )
        .await
    );
    repository
        .mark_seen(new.id, claimed.lease, 4, &["note_kickoff".to_string()])
        .await
        .unwrap();
    assert_eq!(
        repository.row_mappings(new.id).await.unwrap(),
        vec![RowMapping {
            external_id: "note_kickoff".to_string(),
            row_id: kickoff,
            fingerprint: Some([7; 32]),
            refused_at: None,
            revision: Some(edited),
            seen_generation: 4,
            deferred: false,
        }]
    );

    let scan = SyncScan {
        generation: 4,
        clean: false,
        cursor: Some("part-two".to_string()),
    };
    repository
        .finish(
            new.id,
            claimed.lease,
            FinishedRun {
                columns: new.columns.clone(),
                detached_columns: vec![],
                failure: None,
                read_complete: false,
                scan: scan.clone(),
                next_run_in: Duration::ZERO,
            },
        )
        .await
        .unwrap();
    let resumed = repository.claim_due(LEASE).await.unwrap().unwrap();
    assert_eq!(resumed.scan, scan);
    assert_eq!(
        resumed.traceparent, None,
        "the run that answered the request took its traceparent"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_sync_is_never_stored_again(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();

    assert!(repository.delete_sync(database, new.id).await.unwrap());
    repository.insert_sync(new.clone()).await.unwrap();

    assert_eq!(repository.sync(new.id).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_claim_stays_until_its_sync_is_stored(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    insert_user(&pool, BOB).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let bob = MacroUserIdStr::parse_from_str(BOB).unwrap();
    let first = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    let claim = |creator: MacroUserIdStr<'static>, sync_id: SyncId| {
        let repository = repository.clone();
        async move {
            repository
                .claim_source(database, &SyncSource::GranolaMeetings, &creator, sync_id)
                .await
                .unwrap()
        }
    };

    assert_eq!(
        claim(alice.clone(), first.id).await,
        SourceClaim::Pending(first.id)
    );
    // A later create of the source, under any id, is handed the same claim.
    assert_eq!(
        claim(alice.clone(), Uuid::now_v7()).await,
        SourceClaim::Pending(first.id)
    );
    // Bob's Granola is another source.
    let bobs = Uuid::now_v7();
    assert_eq!(claim(bob.clone(), bobs).await, SourceClaim::Pending(bobs));

    repository.finish_claim(first.clone()).await.unwrap();

    let stored = repository.sync(first.id).await.unwrap().unwrap();
    assert_eq!(
        claim(alice.clone(), Uuid::now_v7()).await,
        SourceClaim::Live(stored)
    );
    assert_eq!(claim(bob, Uuid::now_v7()).await, SourceClaim::Pending(bobs));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_refuses_a_deleted_id(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    assert!(repository.delete_sync(database, new.id).await.unwrap());

    assert_eq!(
        repository
            .claim_source(database, &SyncSource::GranolaMeetings, &alice, new.id)
            .await
            .unwrap(),
        SourceClaim::IdTaken
    );
    let fresh = Uuid::now_v7();
    assert_eq!(
        repository
            .claim_source(database, &SyncSource::GranolaMeetings, &alice, fresh)
            .await
            .unwrap(),
        SourceClaim::Pending(fresh)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sync_with_no_claim_is_not_stored(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool);
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);

    assert_eq!(
        repository.finish_claim(new.clone()).await.unwrap(),
        FinishedClaim::Ended
    );

    assert_eq!(repository.sync(new.id).await.unwrap(), None);
}

async fn claim_rows(pool: &PgPool, sync_id: SyncId) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_sync_claims WHERE sync_id = $1"#,
        sync_id,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_refuses_an_id_already_live_in_another_database(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (first_database, first_table) = insert_database(&pool, ALICE).await;
    let (second_database, _) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let first = new_sync(
        first_database,
        first_table,
        ALICE,
        SyncSource::GranolaMeetings,
    );
    let claim = |database: DatabaseId, sync_id: SyncId| {
        let repository = repository.clone();
        let alice = alice.clone();
        async move {
            repository
                .claim_source(database, &SyncSource::GranolaMeetings, &alice, sync_id)
                .await
                .unwrap()
        }
    };
    assert_eq!(
        claim(first_database, first.id).await,
        SourceClaim::Pending(first.id)
    );
    repository.finish_claim(first.clone()).await.unwrap();

    // A create of another database under the same id, admitted before the
    // first finished, claims only now.
    assert_eq!(claim(second_database, first.id).await, SourceClaim::IdTaken);

    assert_eq!(claim_rows(&pool, first.id).await, 0);
    let fresh = Uuid::now_v7();
    assert_eq!(
        claim(second_database, fresh).await,
        SourceClaim::Pending(fresh)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_of_a_busy_slot_is_answered_instead_of_waiting(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let slot = slot_key(database, &SyncSource::GranolaMeetings, &alice).unwrap();
    // Another create holds the slot and does not let go.
    let mut holder = pool.begin().await.unwrap();
    sqlx::query_scalar!(
        "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))::text",
        slot,
    )
    .fetch_one(&mut *holder)
    .await
    .unwrap();

    let claimed = tokio::time::timeout(
        Duration::from_secs(15),
        repository.claim_source(
            database,
            &SyncSource::GranolaMeetings,
            &alice,
            Uuid::now_v7(),
        ),
    )
    .await
    .expect("a busy slot is answered, not waited on");

    assert!(matches!(claimed, Ok(SourceClaim::Busy)), "{claimed:?}");
    // A finish of the slot is answered the same way.
    let finished = tokio::time::timeout(
        Duration::from_secs(15),
        repository.finish_claim(new_sync(
            database,
            table,
            ALICE,
            SyncSource::GranolaMeetings,
        )),
    )
    .await
    .expect("a busy slot is answered, not waited on");
    assert!(matches!(finished, Ok(FinishedClaim::Busy)), "{finished:?}");

    holder.rollback().await.unwrap();
    let fresh = Uuid::now_v7();
    assert_eq!(
        repository
            .claim_source(database, &SyncSource::GranolaMeetings, &alice, fresh)
            .await
            .unwrap(),
        SourceClaim::Pending(fresh)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stopping_a_create_by_its_id_before_it_finishes_ends_its_claim(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, _) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let claim = |sync_id: SyncId| {
        let repository = repository.clone();
        let alice = alice.clone();
        async move {
            repository
                .claim_source(database, &SyncSource::GranolaMeetings, &alice, sync_id)
                .await
                .unwrap()
        }
    };
    let proposed = Uuid::now_v7();
    assert_eq!(claim(proposed).await, SourceClaim::Pending(proposed));

    assert!(repository.delete_sync(database, proposed).await.unwrap());

    assert_eq!(claim_rows(&pool, proposed).await, 0);
    let fresh = Uuid::now_v7();
    assert_eq!(claim(fresh).await, SourceClaim::Pending(fresh));
    assert_eq!(claim(proposed).await, SourceClaim::Pending(fresh));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_whose_slot_another_writer_filled_is_dropped_for_that_sync(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let pending = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    assert_eq!(
        repository
            .claim_source(database, &SyncSource::GranolaMeetings, &alice, pending.id)
            .await
            .unwrap(),
        SourceClaim::Pending(pending.id)
    );
    // A writer that ignores claims, as an older build during a rollout,
    // stores the source's sync under its own id meanwhile.
    let older = NewSyncRecord {
        table_id: {
            let other = Uuid::now_v7();
            sqlx::query!(
                r#"INSERT INTO database_tables (id, database_id, name, position) VALUES ($1, $2, 'Older', 'a1')"#,
                other,
                database.as_uuid(),
            )
            .execute(&pool)
            .await
            .unwrap();
            TableId::from_uuid(other)
        },
        ..new_sync(database, table, ALICE, SyncSource::GranolaMeetings)
    };
    repository.insert_sync(older.clone()).await.unwrap();

    let finished = repository.finish_claim(pending.clone()).await.unwrap();

    let stored = repository.sync(older.id).await.unwrap().unwrap();
    assert_eq!(finished, FinishedClaim::Live(stored));
    assert_eq!(repository.sync(pending.id).await.unwrap(), None);
    assert_eq!(claim_rows(&pool, pending.id).await, 0);
    assert_eq!(repository.database_syncs(database).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_whose_table_is_gone_at_its_finish_stores_nothing(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, _) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let pending = new_sync(
        database,
        TableId::from_uuid(Uuid::now_v7()),
        ALICE,
        SyncSource::GranolaMeetings,
    );
    assert_eq!(
        repository
            .claim_source(database, &SyncSource::GranolaMeetings, &alice, pending.id)
            .await
            .unwrap(),
        SourceClaim::Pending(pending.id)
    );

    // Its table was deleted between the check and the insert.
    let finished = repository.finish_claim(pending.clone()).await;

    assert!(matches!(finished, Ok(FinishedClaim::Ended)), "{finished:?}");
    assert_eq!(repository.sync(pending.id).await.unwrap(), None);
}

/// Abort the first insert into `table` as a deadlock victim.
async fn deadlock_first_insert_into(pool: &PgPool, table: &str) {
    sqlx::raw_sql(&format!(
        r#"
        CREATE SEQUENCE insert_attempts;
        CREATE FUNCTION deadlock_once() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF nextval('insert_attempts') = 1 THEN
                RAISE EXCEPTION 'chosen as a deadlock victim' USING ERRCODE = '40P01';
            END IF;
            RETURN NEW;
        END;
        $$;
        CREATE TRIGGER deadlock_once BEFORE INSERT ON {table}
            FOR EACH ROW EXECUTE FUNCTION deadlock_once();
        "#
    ))
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_chosen_as_a_deadlock_victim_is_interrupted_not_busy(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, _) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    deadlock_first_insert_into(&pool, "database_sync_claims").await;

    let claimed = repository
        .claim_source(
            database,
            &SyncSource::GranolaMeetings,
            &alice,
            Uuid::now_v7(),
        )
        .await;

    assert!(
        matches!(claimed, Ok(SourceClaim::Interrupted)),
        "{claimed:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finish_chosen_as_a_deadlock_victim_is_interrupted_not_busy(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let alice = MacroUserIdStr::parse_from_str(ALICE).unwrap();
    let pending = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository
        .claim_source(database, &SyncSource::GranolaMeetings, &alice, pending.id)
        .await
        .unwrap();
    deadlock_first_insert_into(&pool, "database_syncs").await;

    let finished = repository.finish_claim(pending).await;

    assert!(
        matches!(finished, Ok(FinishedClaim::Interrupted)),
        "{finished:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rows_recorded_revision_only_moves_forward(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    let at = |hour| {
        chrono::DateTime::parse_from_rfc3339(&format!("2026-11-06T{hour:02}:00:00Z"))
            .unwrap()
            .with_timezone(&Utc)
    };
    let kickoff = RowId::from_uuid(Uuid::now_v7());
    let revision = || async { repository.row_mappings(new.id).await.unwrap()[0].revision };

    assert!(
        fenced_write(
            &pool,
            new.id,
            lease,
            &[WrittenRow {
                revision: Some(at(3)),
                ..written("note_kickoff", kickoff)
            }],
        )
        .await
    );
    assert!(
        fenced_write(
            &pool,
            new.id,
            lease,
            &[WrittenRow {
                revision: Some(at(2)),
                ..written("note_kickoff", kickoff)
            }],
        )
        .await
    );
    assert_eq!(revision().await, Some(at(3)));

    repository
        .settle_rows(new.id, lease, &[("note_kickoff".to_string(), Some(at(1)))])
        .await
        .unwrap();
    assert_eq!(revision().await, Some(at(3)));
    repository
        .settle_rows(new.id, lease, &[("note_kickoff".to_string(), Some(at(4)))])
        .await
        .unwrap();
    assert_eq!(revision().await, Some(at(4)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_create_racing_an_unlink_is_refused_once_the_unlink_commits(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();

    // The unlink has deleted the sync and tombstoned its id, uncommitted.
    let mut unlinking = pool.begin().await.unwrap();
    assert!(unlink(&mut unlinking, database, new.id).await.unwrap());
    // A create of the same id, admitted earlier, stores its sync now.
    let mut creating = {
        let repository = repository.clone();
        let new = new.clone();
        tokio::spawn(async move { repository.insert_sync(new).await.unwrap() })
    };
    assert!(
        tokio::time::timeout(Duration::from_secs(1), &mut creating)
            .await
            .is_err(),
        "the create waits for the unlink"
    );
    unlinking.commit().await.unwrap();
    creating.await.unwrap();

    assert_eq!(repository.sync(new.id).await.unwrap(), None);
    assert_eq!(repository.claim_due(LEASE).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finished_run_counts_what_the_ledger_still_lacks(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    let row = |n: u128| RowId::from_uuid(Uuid::from_u128(n));
    // Refused in an earlier part of the scan, reserved and never written,
    // and written.
    repository
        .reserve_rows(
            new.id,
            lease,
            &[
                ("note_refused".to_string(), row(1)),
                ("note_untried".to_string(), row(2)),
            ],
        )
        .await
        .unwrap();
    repository
        .park_rows(new.id, lease, &["note_refused".to_string()])
        .await
        .unwrap();
    assert!(fenced_write(&pool, new.id, lease, &[written("note_written", row(3))]).await);

    repository
        .finish(
            new.id,
            lease,
            FinishedRun {
                columns: new.columns.clone(),
                detached_columns: vec![],
                failure: None,
                read_complete: true,
                scan: SyncScan::default(),
                next_run_in: Duration::ZERO,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        repository.sync(new.id).await.unwrap().unwrap().status,
        SyncStatus::Partial {
            skipped_rows: 2,
            read_complete: true
        }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deferred_rows_count_until_settled_or_written(pool: PgPool) {
    insert_user(&pool, ALICE).await;
    let (database, table) = insert_database(&pool, ALICE).await;
    let repository = PgSyncsRepo::new(pool.clone());
    let new = new_sync(database, table, ALICE, SyncSource::GranolaMeetings);
    repository.insert_sync(new.clone()).await.unwrap();
    let row = |n: u128| RowId::from_uuid(Uuid::from_u128(n));
    let finish_as_read = |lease| {
        let repository = repository.clone();
        let columns = new.columns.clone();
        async move {
            repository
                .finish(
                    new.id,
                    lease,
                    FinishedRun {
                        columns,
                        detached_columns: vec![],
                        failure: None,
                        read_complete: true,
                        scan: SyncScan::default(),
                        next_run_in: Duration::ZERO,
                    },
                )
                .await
                .unwrap()
        }
    };
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    assert!(
        fenced_write(
            &pool,
            new.id,
            lease,
            &[
                written("note_deferred", row(1)),
                written("note_parked", row(2))
            ],
        )
        .await
    );
    // An update left untried, and a refused one whose source went back.
    repository
        .defer_rows(new.id, lease, &["note_deferred".to_string()])
        .await
        .unwrap();
    repository
        .park_rows(new.id, lease, &["note_parked".to_string()])
        .await
        .unwrap();
    assert_eq!(
        finish_as_read(lease).await,
        Some(SyncStatus::Partial {
            skipped_rows: 2,
            read_complete: true
        })
    );

    sqlx::query!("UPDATE database_syncs SET due_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let lease = repository.claim_due(LEASE).await.unwrap().unwrap().lease;
    repository
        .settle_rows(new.id, lease, &[("note_parked".to_string(), None)])
        .await
        .unwrap();
    assert!(fenced_write(&pool, new.id, lease, &[written("note_deferred", row(1))]).await);
    assert_eq!(finish_as_read(lease).await, Some(SyncStatus::Synced));
}
