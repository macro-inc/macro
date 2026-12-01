//! A writer whose run another process adopted: its copies are fenced on the
//! attempt it started as, so it publishes, settles and removes nothing.

use super::*;
use crate::domain::ports::{DriveCopy, NotionRunRepo, RunAttempt};

const PLAN_DOC: &str = "1DocPlan00000000001";

/// Plan, present and approve `owner`'s Drive on `service`; its write runs
/// on the service's job tracker.
async fn begin_write(pool: &PgPool, service: &Service, owner: &MacroUserIdStr<'static>) {
    service
        .prepare_workspace_import(
            owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(pool, service, owner).await;
    service
        .start_workspace_write(
            owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
}

/// Let `owner`'s run lease lapse, as a writer that stopped beating does.
async fn expire_lease(pool: &PgPool, owner: &MacroUserIdStr<'static>) {
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - interval '1 second' WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The Doc's ledger row: its id, status and the document it points at.
async fn plan_row(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
) -> (Uuid, String, Option<String>) {
    let row = sqlx::query!(
        "SELECT id, status, entity_id FROM import_entity WHERE user_id = $1 AND source = 'google_drive' AND foreign_id = $2",
        owner.as_ref(),
        PLAN_DOC
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (row.id, row.status, row.entity_id)
}

/// The document id generation `object` of `row` was recorded under.
async fn generation(pool: &PgPool, row: Uuid, object: &str) -> Uuid {
    sqlx::query_scalar!(
        "SELECT macro_id FROM import_entity_written WHERE import_id = $1 AND kind = 'document' AND object = $2",
        row,
        object
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn document_rows(pool: &PgPool, id: Uuid) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM "Document" WHERE id = $1"#,
        id.to_string()
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_writer_whose_run_was_adopted_mid_upload_publishes_nothing_in_either_order(pool: PgPool) {
    for adopter_settles_first in [true, false] {
        let case = if adopter_settles_first {
            "the adopter settles before the old writer resumes"
        } else {
            "the old writer resumes while the adopter is uploading"
        };
        let owner = teammate(
            &pool,
            &format!("drive-fence-{adopter_settles_first}"),
            Uuid::now_v7(),
        )
        .await;
        let reader = Arc::new(reader());
        let writer = Arc::new(Macro::default());
        // A is held mid-upload of the Doc: its row made, nothing stored.
        let a_upload = Pause::on(&writer, "Launch plan");
        let b_upload = (!adopter_settles_first).then(|| Pause::on(&writer, "Launch plan"));
        let a_jobs = TaskTracker::new();
        let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
        begin_write(&pool, &a, &owner).await;
        a_upload.reached.notified().await;

        // A stops beating; B adopts the run on a report read and writes.
        expire_lease(&pool, &owner).await;
        let b_jobs = TaskTracker::new();
        let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
        b.workspace_import_report(&owner, ImportSource::GoogleDrive)
            .await
            .unwrap();
        b_jobs.close();
        a_jobs.close();
        match &b_upload {
            None => {
                b_jobs.wait().await;
                a_upload.release.notify_one();
                a_jobs.wait().await;
            }
            Some(b_upload) => {
                b_upload.reached.notified().await;
                a_upload.release.notify_one();
                a_jobs.wait().await;
                b_upload.release.notify_one();
                b_jobs.wait().await;
            }
        }
        writer.refresh().await;

        let report = b
            .workspace_import_report(&owner, ImportSource::GoogleDrive)
            .await
            .unwrap();
        assert_eq!(
            report.status,
            Some(RunStatus::Completed),
            "{case}: {report:?}"
        );
        let (row, status, entity) = plan_row(&pool, &owner).await;
        let first = generation(&pool, row, "").await;
        let second = generation(&pool, row, "generation:1").await;
        // The ledger points at B's generation, the only live copy.
        assert_eq!(status, "imported", "{case}");
        assert_eq!(entity, Some(second.to_string()), "{case}");
        let live: Vec<Uuid> = writer
            .documents
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, made)| made.name == "Launch plan" && made.ready)
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(live, vec![second], "{case}");
        // A published nothing: its copy never became a document anyone sees.
        assert_eq!(document_rows(&pool, first).await, 0, "{case}");
        // What A's upload left after B's cleanup is an unreachable snapshot
        // (B removed the row first); when A finished first, B removed both.
        let orphans = writer.orphans.lock().unwrap().clone();
        if adopter_settles_first {
            assert_eq!(orphans, HashSet::from([first]), "{case}");
        } else {
            assert!(orphans.is_empty(), "{case}: {orphans:?}");
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_superseded_writer_whose_upload_fails_marks_and_removes_nothing(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-failure", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let a_upload = Pause::on(&writer, "Launch plan");
    a_upload
        .fails
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let b_upload = Pause::on(&writer, "Launch plan");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    begin_write(&pool, &a, &owner).await;
    a_upload.reached.notified().await;
    expire_lease(&pool, &owner).await;
    let b_jobs = TaskTracker::new();
    let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
    b.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_upload.reached.notified().await;

    // A's upload fails while B is writing the same Doc: A must not mark the
    // row B is writing, nor clean anything up.
    a_upload.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    let (_, status, _) = plan_row(&pool, &owner).await;
    assert_eq!(status, "importing");

    b_upload.release.notify_one();
    b_jobs.close();
    b_jobs.wait().await;
    writer.refresh().await;
    let report = b
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let (row, status, entity) = plan_row(&pool, &owner).await;
    let second = generation(&pool, row, "generation:1").await;
    assert_eq!(status, "imported");
    assert_eq!(entity, Some(second.to_string()));
    assert!(writer.documents.lock().unwrap()[&second].ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn adoption_never_overtakes_an_in_flight_publish_and_then_fences_the_old_attempt(
    pool: PgPool,
) {
    let owner = teammate(&pool, "drive-fence-lock", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let a_upload = Pause::on(&writer, "Launch plan");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    begin_write(&pool, &a, &owner).await;
    a_upload.reached.notified().await;
    let (row, _, _) = plan_row(&pool, &owner).await;
    let copy = generation(&pool, row, "").await;
    let instance = sqlx::query_scalar!(
        "SELECT lease_owner FROM import_run WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let attempt = repo
        .run_attempt(
            &owner,
            ImportSource::GoogleDrive,
            instance,
            RunStatus::Importing,
        )
        .await
        .unwrap()
        .unwrap();
    expire_lease(&pool, &owner).await;

    // A publish in flight: it holds the run and the ledger row and waits on
    // the document, which another transaction holds.
    let mut holder = pool.begin().await.unwrap();
    sqlx::query!(
        r#"SELECT id FROM "Document" WHERE id = $1 FOR UPDATE"#,
        copy.to_string()
    )
    .fetch_one(&mut *holder)
    .await
    .unwrap();
    let publish = tokio::spawn({
        let repo = repo.clone();
        let owner = owner.clone();
        async move {
            repo.publish_drive_copy(
                &owner,
                attempt,
                &DriveCopy {
                    row,
                    document: copy,
                    entity_type: "md",
                    publish: true,
                    location: "sync_service",
                },
            )
            .await
        }
    });
    let waiting = async {
        loop {
            let waiting = sqlx::query_scalar!(
                r#"SELECT COUNT(*) AS "count!" FROM pg_stat_activity WHERE wait_event_type = 'Lock' AND query LIKE '%UPDATE "Document"%'"#
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting > 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), waiting)
        .await
        .expect("the publish waits on the document");

    // Adoption takes stalled runs `FOR UPDATE SKIP LOCKED`: while the
    // publish holds the run it takes nothing, never the run under it.
    let adopt = || {
        repo.adopt_stalled_runs(
            Some(&owner),
            Uuid::now_v7(),
            Duration::from_secs(30),
            Duration::from_secs(90),
            10,
        )
    };
    assert!(
        adopt().await.unwrap().is_empty(),
        "adoption skips the run a publish holds"
    );
    holder.commit().await.unwrap();
    assert!(
        publish.await.unwrap().unwrap(),
        "the in-flight publish lands"
    );
    assert_eq!(adopt().await.unwrap().len(), 1);

    // The old attempt is fenced from now on.
    assert_eq!(
        repo.run_attempt(
            &owner,
            ImportSource::GoogleDrive,
            instance,
            RunStatus::Importing
        )
        .await
        .unwrap(),
        None
    );
    assert!(
        !repo
            .remove_superseded_drive_copy(&owner, attempt, row, copy)
            .await
            .unwrap()
    );
    let stale = RunAttempt {
        owner: attempt.owner,
        adoptions: attempt.adoptions,
    };
    assert!(
        !repo
            .publish_drive_copy(
                &owner,
                stale,
                &DriveCopy {
                    row,
                    document: copy,
                    entity_type: "md",
                    publish: false,
                    location: "sync_service",
                },
            )
            .await
            .unwrap()
    );
    // A resumes, finds itself superseded and changes nothing more.
    a_upload.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    writer.refresh().await;
    let (_, status, entity) = plan_row(&pool, &owner).await;
    assert_eq!(status, "imported");
    assert_eq!(entity, Some(copy.to_string()));
    assert!(writer.documents.lock().unwrap()[&copy].ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_another_plan_replaced_writes_no_totals(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-plan", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone());
    let instance = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status, lease_owner, lease_expires_at) VALUES ($1, 'google_drive', 'running', $2, NOW() + interval '30 seconds')",
        owner.as_ref(),
        instance
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, instance, first)
            .await
            .unwrap()
    );
    // A newer plan of the same run takes the mark before the first one
    // finishes reading.
    let second = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, instance, second)
            .await
            .unwrap()
    );
    assert!(
        !repo
            .set_inventory_summary(
                &owner,
                ImportSource::GoogleDrive,
                first,
                serde_json::json!({ "items": 1 })
            )
            .await
            .unwrap()
    );
    assert!(
        repo.set_inventory_summary(
            &owner,
            ImportSource::GoogleDrive,
            second,
            serde_json::json!({ "items": 2 })
        )
        .await
        .unwrap()
    );
    // Once the run left planning, no plan writes totals.
    sqlx::query!(
        "UPDATE import_run SET status = 'failed' WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        !repo
            .set_inventory_summary(
                &owner,
                ImportSource::GoogleDrive,
                second,
                serde_json::json!({ "items": 3 })
            )
            .await
            .unwrap()
    );
    let summary = sqlx::query_scalar!(
        "SELECT plan_summary FROM import_run WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(summary["items"], 2);
}
