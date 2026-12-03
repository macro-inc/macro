//! Transactions interleaved on purpose: each side held at a named point,
//! so the order every path takes its locks is exercised for real.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stop_waits_for_a_claimed_table_write_already_past_its_fence(pool: PgPool) {
    let (syncs, _, databases, owner, database) = cut_off_syncs(&pool).await;
    let before = table_count(&databases, database).await;
    // Hold every new table's commit at a deferred check until the test lets
    // go.
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION hold_commit() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            PERFORM pg_advisory_lock_shared(4243);
            RETURN NULL;
        END;
        $$;
        CREATE CONSTRAINT TRIGGER hold_commit AFTER INSERT ON database_tables
            DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION hold_commit();
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::raw_sql("SELECT pg_advisory_lock(4243)")
        .execute(&mut *holder)
        .await
        .unwrap();
    let proposed = Uuid::now_v7();

    // The create's table write passes its fence and waits at its commit.
    let creating = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: proposed,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    until_lock_waiter(&pool, None, Some(4243)).await;

    // A stop by the proposed id waits for that write, so it never lands
    // after the stop.
    let mut stopping = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move { syncs.delete_sync(receipt, proposed).await }
    });
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), &mut stopping)
            .await
            .is_err(),
        "the stop waits for the table write"
    );
    sqlx::raw_sql("SELECT pg_advisory_unlock(4243)")
        .execute(&mut *holder)
        .await
        .unwrap();

    stopping.await.unwrap().unwrap();
    let created = creating.await.unwrap();
    assert!(
        matches!(created, Err(DatabaseSyncError::ClaimEnded)),
        "{created:?}"
    );
    // A stop keeps the table it made; no sync and no claim remain.
    assert_eq!(table_count(&databases, database).await, before + 1);
    assert!(
        syncs
            .list_syncs(edits(&owner, database))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(claim_rows(&pool).await, 0);
}

/// A pool whose connections name themselves `name`, so a test trigger can
/// tell their transactions apart.
async fn named_pool(pool: &PgPool, name: &str) -> PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_with((*pool.connect_options()).clone().application_name(name))
        .await
        .unwrap()
}

/// Until a backend named `name` waits for a lock in this test's database.
async fn until_waiting(pool: &PgPool, name: &str) {
    until_lock_waiter(pool, Some(name), None).await;
}

/// Until a backend of this test's database waits for a lock: one named
/// `name`, or one waiting on advisory key `advisory`. Postgres signals no
/// event when a backend starts waiting, and a notification is only
/// delivered at commit, so `pg_locks` is the only witness; the wait is one
/// statement, looping inside the server.
async fn until_lock_waiter(pool: &PgPool, name: Option<&str>, advisory: Option<i64>) {
    assert!(lock_waiter(pool, name, advisory).await, "no backend waited");
}

/// Whether a backend of this test's database waited for a lock as
/// [`until_lock_waiter`] describes, before the server's own deadline (15
/// seconds, inside the client's 20) or before [`stop_lock_waits`] ends
/// the wait.
async fn lock_waiter(pool: &PgPool, name: Option<&str>, advisory: Option<i64>) -> bool {
    sqlx::raw_sql(
        r#"
        CREATE TABLE IF NOT EXISTS lock_waits_stopped ();
        CREATE OR REPLACE FUNCTION wait_for_lock_waiter(p_name TEXT, p_key BIGINT)
        RETURNS BOOLEAN LANGUAGE plpgsql AS $$
        DECLARE
            deadline TIMESTAMPTZ := clock_timestamp() + INTERVAL '15 seconds';
        BEGIN
            WHILE clock_timestamp() < deadline LOOP
                -- Activity is read once per transaction unless cleared.
                PERFORM pg_stat_clear_snapshot();
                IF EXISTS (
                    SELECT 1 FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid
                    WHERE NOT l.granted AND a.datname = current_database()
                        AND (p_name IS NULL OR a.application_name = p_name)
                        AND (p_key IS NULL OR (l.locktype = 'advisory' AND l.objid = p_key))
                ) THEN
                    RETURN true;
                END IF;
                IF EXISTS (SELECT 1 FROM lock_waits_stopped) THEN
                    RETURN false;
                END IF;
                PERFORM pg_sleep(0.005);
            END LOOP;
            RETURN false;
        END;
        $$;
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    // Test-chosen names and keys, written in as literals: the function is
    // the test's own, so a checked query cannot name it.
    let name = name.map_or("NULL".to_string(), |name| format!("'{name}'"));
    let advisory = advisory.map_or("NULL".to_string(), |key| key.to_string());
    let row = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        sqlx::raw_sql(&format!("SELECT wait_for_lock_waiter({name}, {advisory})")).fetch_one(pool),
    )
    .await
    .expect("the server's deadline is inside this one")
    .unwrap();
    sqlx::Row::get::<bool, _>(&row, 0)
}

/// End every [`lock_waiter`] of this test's database still waiting.
async fn stop_lock_waits(pool: &PgPool) {
    sqlx::raw_sql("INSERT INTO lock_waits_stopped DEFAULT VALUES")
        .execute(pool)
        .await
        .unwrap();
}

/// Delete a synced table and stop its sync at once, one of them held after
/// it tombstoned the id until the other waits: both finish, with no sync
/// left and one tombstone.
async fn delete_table_and_stop(pool: PgPool, held: &'static str) {
    let (_, _, sync) = granola_sync(&pool, vec![]).await;
    // Hold the named transaction right after it tombstones the id.
    sqlx::raw_sql(
        r#"
        CREATE FUNCTION hold_after_tombstone() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF current_setting('application_name') = TG_ARGV[0] THEN
                PERFORM pg_advisory_lock_shared(4244);
            END IF;
            RETURN NULL;
        END;
        $$;
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(&format!(
        "CREATE TRIGGER hold_after_tombstone AFTER INSERT ON database_sync_tombstones \
         FOR EACH ROW EXECUTE FUNCTION hold_after_tombstone('{held}')"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::raw_sql("SELECT pg_advisory_lock(4244)")
        .execute(&mut *holder)
        .await
        .unwrap();
    let tables = named_pool(&pool, "table").await;
    let stops = PgSyncsRepo::new(named_pool(&pool, "stop").await);
    let delete_table = {
        let table = *sync.table_id.as_uuid();
        move || async move {
            sqlx::query!("DELETE FROM database_tables WHERE id = $1", table)
                .execute(&tables)
                .await
                .map(|_| ())
        }
    };
    let stop = {
        let sync = sync.clone();
        move || async move { stops.delete_sync(sync.database_id, sync.id).await }
    };

    let (first, second) = if held == "table" {
        let first = tokio::spawn(delete_table());
        until_waiting(&pool, "table").await;
        let second = tokio::spawn(stop());
        until_waiting(&pool, "stop").await;
        (
            tokio::spawn(async move { first.await.unwrap().map_err(|error| error.to_string()) }),
            tokio::spawn(async move {
                second
                    .await
                    .unwrap()
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }),
        )
    } else {
        let first = tokio::spawn(stop());
        until_waiting(&pool, "stop").await;
        let second = tokio::spawn(delete_table());
        until_waiting(&pool, "table").await;
        (
            tokio::spawn(async move {
                first
                    .await
                    .unwrap()
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }),
            tokio::spawn(async move { second.await.unwrap().map_err(|error| error.to_string()) }),
        )
    };
    sqlx::raw_sql("SELECT pg_advisory_unlock(4244)")
        .execute(&mut *holder)
        .await
        .unwrap();

    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert!(first.is_ok() && second.is_ok(), "{first:?} {second:?}");
    let left = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_syncs WHERE id = $1"#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let tombstones = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM database_sync_tombstones WHERE sync_id = $1"#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((left, tombstones), (0, 1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_table_delete_held_after_its_tombstone_and_a_stop_both_finish(pool: PgPool) {
    delete_table_and_stop(pool, "table").await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stop_held_after_its_tombstone_and_a_table_delete_both_finish(pool: PgPool) {
    delete_table_and_stop(pool, "stop").await;
}

/// Hold any transaction named `name` at a row trigger `trigger` on `table`
/// (`when`, e.g. `AFTER DELETE`), on advisory key `key`, until the returned
/// connection lets go. The held transaction stops bounding its lock waits,
/// so the hold itself never times it out.
async fn hold_at(
    pool: &PgPool,
    trigger: &str,
    when: &str,
    table: &str,
    name: &str,
    key: i64,
) -> sqlx::pool::PoolConnection<sqlx::Postgres> {
    sqlx::raw_sql(
        r#"
        CREATE OR REPLACE FUNCTION hold_named() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF current_setting('application_name') = TG_ARGV[0] THEN
                PERFORM set_config('lock_timeout', '0', true);
                PERFORM pg_advisory_lock_shared(TG_ARGV[1]::BIGINT);
            END IF;
            RETURN COALESCE(NEW, OLD);
        END;
        $$;
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(&format!(
        "CREATE TRIGGER {trigger} {when} ON {table} \
         FOR EACH ROW EXECUTE FUNCTION hold_named('{name}', '{key}')"
    ))
    .execute(pool)
    .await
    .unwrap();
    let mut holder = pool.acquire().await.unwrap();
    sqlx::query_scalar!("SELECT pg_advisory_lock($1)::text", key)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    holder
}

async fn let_go(mut holder: sqlx::pool::PoolConnection<sqlx::Postgres>, key: i64) {
    sqlx::query_scalar!("SELECT pg_advisory_unlock($1)", key)
        .fetch_one(&mut *holder)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_promotion_past_its_table_and_a_permanent_database_delete_both_finish(pool: PgPool) {
    let (syncs, tables, _, owner, database) = cut_off_syncs(&pool).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    *tables.held.lock().unwrap() = Some((reached.clone(), Arc::default()));
    let first = Uuid::now_v7();
    // A create commits its table and claim, then stops before promoting.
    let cut_off = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: first,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    cut_off.abort();
    let _ = cut_off.await;
    let table = database_syncs_core::source::table_id(first);
    // The delete is held once it holds the database entity and has
    // cascaded to the syncs and claims, before it reaches the tables.
    let holder = hold_at(
        &pool,
        "aaa_hold_after_cascades",
        "AFTER DELETE",
        "database_entities",
        "delete",
        4245,
    )
    .await;
    let deletes = named_pool(&pool, "delete").await;
    let finishes = PgSyncsRepo::new(named_pool(&pool, "finish").await);

    let deleting = tokio::spawn(async move {
        sqlx::query!(
            "DELETE FROM database_entities WHERE database_id = $1",
            database.as_uuid()
        )
        .execute(&deletes)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
    });
    until_lock_waiter(&pool, Some("delete"), Some(4245)).await;
    let finishing = tokio::spawn({
        let owner = owner.clone();
        async move {
            finishes
                .finish_claim(database_syncs_core::models::NewSyncRecord {
                    id: first,
                    database_id: database,
                    table_id: table,
                    created_by: owner,
                    source: SyncSource::GranolaMeetings,
                    columns: vec![],
                })
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_waiting(&pool, "finish").await;
    let_go(holder, 4245).await;

    let (deleted, finished) = (deleting.await.unwrap(), finishing.await.unwrap());
    assert!(deleted.is_ok(), "{deleted:?}");
    assert!(
        matches!(
            finished,
            Ok(database_syncs_core::models::FinishedClaim::Ended)
        ),
        "{finished:?}"
    );
    let left = sqlx::query_scalar!(
        r#"SELECT (SELECT COUNT(*) FROM database_syncs WHERE id = $1)
            + (SELECT COUNT(*) FROM database_sync_claims WHERE sync_id = $1)
            + (SELECT COUNT(*) FROM database_tables WHERE id = $2) AS "left!""#,
        first,
        table.as_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_a_stop_and_a_late_promotion_of_one_sync_all_finish(pool: PgPool) {
    let (_, _, sync) = granola_sync(&pool, vec![]).await;
    let lease = PgSyncsRepo::new(pool.clone())
        .claim_due(std::time::Duration::from_secs(600))
        .await
        .unwrap()
        .unwrap()
        .lease;
    let workers = named_pool(&pool, "worker").await;
    let entity_access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        workers.clone(),
    )));
    let tables = DatabasesServiceTables::new(Arc::new(databases::wiring::build_service(
        workers,
        entity_access,
        Unheard,
        NoopMacroEventBroker,
    )));
    // The run is held right after its fence recorded the row it writes.
    let holder = hold_at(
        &pool,
        "hold_after_fence",
        "AFTER INSERT",
        "database_sync_rows",
        "worker",
        4246,
    )
    .await;

    let writing = tokio::spawn({
        let sync = sync.clone();
        async move {
            let row = databases_types::RowId::from_uuid(Uuid::now_v7());
            let written = [database_syncs_core::ports::WrittenRow {
                external_id: "note_kickoff".to_string(),
                row_id: row,
                fingerprint: [1; 32],
                revision: None,
            }];
            tables
                .apply_fenced(
                    edits(&sync.created_by, sync.database_id),
                    databases::domain::models::Viewer {
                        user_id: sync.created_by.clone(),
                        acting_bot: None,
                    },
                    vec![databases_types::DatabaseOp::Rows {
                        table: sync.table_id,
                        change: databases_types::RowsChange::Insert {
                            rows: vec![vec![CellWrite {
                                column: sync.columns[0].column,
                                value: CellValue::Text("Kickoff".to_string()),
                            }]],
                            ids: Some(vec![row]),
                        },
                    }],
                    database_syncs_core::ports::SyncFence {
                        sync_id: sync.id,
                        lease,
                        written: &written,
                    },
                )
                .await
                .map(|_| ())
                .map_err(|error| format!("{error:?}"))
        }
    });
    until_lock_waiter(&pool, Some("worker"), Some(4246)).await;
    let stopping = tokio::spawn({
        let stops = PgSyncsRepo::new(named_pool(&pool, "stop").await);
        let sync = sync.clone();
        async move {
            stops
                .delete_sync(sync.database_id, sync.id)
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_waiting(&pool, "stop").await;
    // A second create of the same claim reaches its promotion late.
    let mut finishing = tokio::spawn({
        let finishes = PgSyncsRepo::new(named_pool(&pool, "finish").await);
        let sync = sync.clone();
        async move {
            finishes
                .finish_claim(database_syncs_core::models::NewSyncRecord {
                    id: sync.id,
                    database_id: sync.database_id,
                    table_id: sync.table_id,
                    created_by: sync.created_by.clone(),
                    source: sync.source.clone(),
                    columns: sync.columns.clone(),
                })
                .await
                .map_err(|error| error.to_string())
        }
    });
    // On the old order the promotion waits; now it answers at once. Either
    // ends the wait for it, which is then stopped in the server.
    let mut waiter = tokio::spawn({
        let pool = pool.clone();
        async move { lock_waiter(&pool, Some("finish"), None).await }
    });
    let finished_early = tokio::select! {
        finished = &mut finishing => {
            stop_lock_waits(&pool).await;
            waiter.await.unwrap();
            Some(finished.unwrap())
        }
        waited = &mut waiter => {
            assert!(waited.unwrap(), "the promotion neither answered nor waited");
            None
        }
    };
    let_go(holder, 4246).await;

    let finished = match finished_early {
        Some(finished) => finished,
        None => finishing.await.unwrap(),
    };
    let (written, stopped) = (writing.await.unwrap(), stopping.await.unwrap());
    assert!(written.is_ok(), "{written:?}");
    assert!(matches!(stopped, Ok(true)), "{stopped:?}");
    assert!(
        matches!(
            finished,
            Ok(database_syncs_core::models::FinishedClaim::Live(_)
                | database_syncs_core::models::FinishedClaim::Ended)
        ),
        "{finished:?}"
    );
    let left = sqlx::query!(
        r#"SELECT (SELECT COUNT(*) FROM database_syncs WHERE id = $1) AS "syncs!",
            (SELECT COUNT(*) FROM database_sync_tombstones WHERE sync_id = $1) AS "tombstones!""#,
        sync.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((left.syncs, left.tombstones), (0, 1));
}

/// Delete a profile as the account service does
/// (`macro_db_client::user::delete_user`), on a pool named `profile`.
fn delete_profile(
    pool: PgPool,
    user: MacroUserIdStr<'static>,
) -> tokio::task::JoinHandle<Result<(), String>> {
    tokio::spawn(async move {
        let macro_user_id = sqlx::query_scalar!(
            r#"SELECT macro_user_id AS "macro_user_id!" FROM "User" WHERE id = $1"#,
            user.as_ref(),
        )
        .fetch_one(&pool)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query!(
            r#"DELETE FROM "User" WHERE macro_user_id = $2 AND lower(id) = lower($1) RETURNING id"#,
            user.as_ref(),
            macro_user_id,
        )
        .fetch_one(&pool)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_and_its_creators_profile_deletion_both_finish(pool: PgPool) {
    let (_, _, _, owner, database) = cut_off_syncs(&pool).await;
    let proposed = Uuid::now_v7();
    // The claim is held just before it inserts, holding what it took first.
    let holder = hold_at(
        &pool,
        "hold_before_claim",
        "BEFORE INSERT",
        "database_sync_claims",
        "claim",
        4247,
    )
    .await;
    let claiming = tokio::spawn({
        let claims = PgSyncsRepo::new(named_pool(&pool, "claim").await);
        let owner = owner.clone();
        async move {
            claims
                .claim_source(database, &SyncSource::GranolaMeetings, &owner, proposed)
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_lock_waiter(&pool, Some("claim"), Some(4247)).await;
    let deleting = delete_profile(named_pool(&pool, "profile").await, owner.clone());
    until_waiting(&pool, "profile").await;
    let_go(holder, 4247).await;

    let (claimed, deleted) = (claiming.await.unwrap(), deleting.await.unwrap());
    assert!(deleted.is_ok(), "{deleted:?}");
    assert!(
        matches!(
            claimed,
            Ok(database_syncs_core::models::SourceClaim::Pending(id)) if id == proposed
        ),
        "{claimed:?}"
    );
    assert_eq!(claim_rows(&pool).await, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_promotion_and_its_creators_profile_deletion_both_finish(pool: PgPool) {
    let (syncs, tables, _, owner, database) = cut_off_syncs(&pool).await;
    let reached = Arc::new(tokio::sync::Notify::new());
    *tables.held.lock().unwrap() = Some((reached.clone(), Arc::default()));
    let first = Uuid::now_v7();
    // A create commits its table and claim, then stops before promoting.
    let cut_off = tokio::spawn({
        let syncs = syncs.clone();
        let receipt = edits(&owner, database);
        async move {
            syncs
                .create_sync(
                    receipt,
                    NewSync {
                        id: first,
                        source: SyncSource::GranolaMeetings,
                    },
                )
                .await
        }
    });
    reached.notified().await;
    cut_off.abort();
    let _ = cut_off.await;
    // The promotion is held just before it inserts the sync, holding what
    // it took first.
    let holder = hold_at(
        &pool,
        "hold_before_promotion",
        "BEFORE INSERT",
        "database_syncs",
        "finish",
        4248,
    )
    .await;
    let finishing = tokio::spawn({
        let finishes = PgSyncsRepo::new(named_pool(&pool, "finish").await);
        let owner = owner.clone();
        async move {
            finishes
                .finish_claim(database_syncs_core::models::NewSyncRecord {
                    id: first,
                    database_id: database,
                    table_id: database_syncs_core::source::table_id(first),
                    created_by: owner,
                    source: SyncSource::GranolaMeetings,
                    columns: vec![],
                })
                .await
                .map_err(|error| error.to_string())
        }
    });
    until_lock_waiter(&pool, Some("finish"), Some(4248)).await;
    let deleting = delete_profile(named_pool(&pool, "profile").await, owner.clone());
    until_waiting(&pool, "profile").await;
    let_go(holder, 4248).await;

    let (finished, deleted) = (finishing.await.unwrap(), deleting.await.unwrap());
    assert!(deleted.is_ok(), "{deleted:?}");
    assert!(
        matches!(
            finished,
            Ok(database_syncs_core::models::FinishedClaim::Stored(_)
                | database_syncs_core::models::FinishedClaim::Ended)
        ),
        "{finished:?}"
    );
    let left = sqlx::query_scalar!(
        r#"SELECT (SELECT COUNT(*) FROM database_syncs WHERE id = $1)
            + (SELECT COUNT(*) FROM database_sync_claims WHERE sync_id = $1) AS "left!""#,
        first,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_profiles_with_claims_in_each_others_databases_both_delete(pool: PgPool) {
    let (_, _, databases, alice, alices_database) = cut_off_syncs(&pool).await;
    let bob = unique_user();
    insert_user(&pool, bob.as_ref()).await;
    let bobs_database = databases
        .create_database(databases::domain::models::CreateDatabase {
            name: "Bob's meetings".to_string(),
            owner_id: bob.clone(),
            acting_bot: None,
            first_table: None,
        })
        .await
        .unwrap()
        .id;
    // Each starts syncing their own meetings into the other's database.
    let claims = PgSyncsRepo::new(pool.clone());
    for (database, creator) in [(bobs_database, &alice), (alices_database, &bob)] {
        let claimed = claims
            .claim_source(
                database,
                &SyncSource::GranolaMeetings,
                creator,
                Uuid::now_v7(),
            )
            .await
            .unwrap();
        assert!(matches!(
            claimed,
            database_syncs_core::models::SourceClaim::Pending(_)
        ));
    }
    // Each profile delete is held after the first claim it deletes.
    let alices_hold = hold_at(
        &pool,
        "hold_alices_profile",
        "AFTER DELETE",
        "database_sync_claims",
        "profile_alice",
        4251,
    )
    .await;
    let bobs_hold = hold_at(
        &pool,
        "hold_bobs_profile",
        "AFTER DELETE",
        "database_sync_claims",
        "profile_bob",
        4252,
    )
    .await;

    let alices_delete = delete_profile(named_pool(&pool, "profile_alice").await, alice);
    let bobs_delete = delete_profile(named_pool(&pool, "profile_bob").await, bob);
    until_lock_waiter(&pool, Some("profile_alice"), Some(4251)).await;
    // Bob's delete waits too: at his own hold, or behind Alice's on a claim
    // they both delete first.
    until_waiting(&pool, "profile_bob").await;
    let_go(alices_hold, 4251).await;
    let_go(bobs_hold, 4252).await;

    let (alices, bobs) = (alices_delete.await.unwrap(), bobs_delete.await.unwrap());
    assert!(alices.is_ok() && bobs.is_ok(), "{alices:?} {bobs:?}");
    assert_eq!(claim_rows(&pool).await, 0);
    // A claim reaches a profile delete only through its database: its owner
    // has no foreign key, so no second cascade path can cross the first.
    let owner_keys = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "keys!" FROM pg_constraint c
           JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
           WHERE c.conrelid = 'database_sync_claims'::regclass AND c.contype = 'f'
               AND a.attname = 'owner'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owner_keys, 0);
}
