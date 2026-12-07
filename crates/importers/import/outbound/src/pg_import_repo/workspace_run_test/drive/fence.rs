//! A writer whose run another process adopted: its copies are fenced on the
//! attempt it started as, so it publishes, settles and removes nothing.

use super::*;
use import_core::ports::{DriveCopy, DriveRowFailure, NotionRunRepo, RunAttempt, RunLease};

const PLAN_DOC: &str = "1DocPlan00000000001";
const BRIEF: &str = "1PdfBrief0000000001";

/// Plan, present and approve `owner`'s Drive on `service`; its write runs
/// on the service's job tracker.
async fn begin_write(pool: &PgPool, service: &Service, owner: &MacroUserIdStr<'static>) -> Uuid {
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
    review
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

/// The attempt holding `owner`'s Drive run now.
async fn current_attempt(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> RunAttempt {
    RunAttempt(
        sqlx::query_scalar!(
            "SELECT attempt_id FROM import_run WHERE user_id = $1 AND source = 'google_drive'",
            owner.as_ref()
        )
        .fetch_one(pool)
        .await
        .unwrap()
        .unwrap(),
    )
}

/// The Doc's ledger row: its id, status and the document it points at.
async fn plan_row(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
) -> (Uuid, String, Option<String>) {
    ledger_row(pool, owner, PLAN_DOC).await
}

/// Drive item `file`'s ledger row: its id, status and the document it
/// points at.
async fn ledger_row(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    file: &str,
) -> (Uuid, String, Option<String>) {
    let row = sqlx::query!(
        "SELECT id, status, entity_id FROM import_entity WHERE user_id = $1 AND source = 'google_drive' AND foreign_id = $2",
        owner.as_ref(),
        file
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

/// Whether document `id` is in its owner's trash (a trashed stale copy).
async fn in_trash(pool: &PgPool, id: Uuid) -> bool {
    documents_outbound::import_copies::test_support::read(pool, id)
        .await
        .unwrap()
        .is_some_and(|row| row.trashed)
}

/// 1 when document `id` exists outside the trash (visible to its owner).
async fn document_rows(pool: &PgPool, id: Uuid) -> i64 {
    i64::from(
        documents_outbound::import_copies::test_support::read(pool, id)
            .await
            .unwrap()
            .is_some_and(|row| !row.trashed),
    )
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
        // A published nothing. Its copy is a Doc, whose body nothing proves
        // untouched, so it stays, unpublished, and is never removed.
        assert_eq!(document_rows(&pool, first).await, 1, "{case}");
        assert!(!writer.documents.lock().unwrap()[&first].ready, "{case}");
        let orphans = writer.orphans.lock().unwrap().clone();
        assert!(orphans.is_empty(), "{case}: {orphans:?}");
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
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let attempt = current_attempt(&pool, &owner).await;
    expire_lease(&pool, &owner).await;

    // A publish in flight: its transaction is open, holding the run, the
    // ledger row and the document.
    let mut publishing = pool.begin().await.unwrap();
    assert!(
        repo.publish_drive_copy_in(
            &mut publishing,
            &owner,
            attempt,
            &DriveCopy {
                row,
                document: copy,
                entity_type: "md",
                publish: true,
                location: documents_core::content::DocumentContentLocation::SyncService,
            },
        )
        .await
        .unwrap()
    );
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
    publishing.commit().await.unwrap();
    assert_eq!(adopt().await.unwrap().len(), 1);

    // The old attempt is fenced from now on.
    assert!(
        !repo
            .holds_attempt(&owner, ImportSource::GoogleDrive, attempt)
            .await
            .unwrap()
    );
    assert_eq!(
        repo.remove_superseded_drive_copy(&owner, attempt, row, copy)
            .await
            .unwrap(),
        import_core::ports::StaleCopyOutcome::Waiting
    );
    let stale = attempt;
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
                    location: documents_core::content::DocumentContentLocation::SyncService,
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
    let held = RunLease {
        owner: instance,
        epoch: 0,
        review: None,
        attempt: Uuid::now_v7(),
    };
    let attempt = RunAttempt(held.attempt);
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status, lease_owner, lease_expires_at, attempt_id) VALUES ($1, 'google_drive', 'running', $2, NOW() + interval '30 seconds', $3)",
        owner.as_ref(),
        instance,
        held.attempt
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, held, first)
            .await
            .unwrap()
    );
    // A newer plan of the same run takes the mark before the first one
    // finishes reading.
    let second = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, held, second)
            .await
            .unwrap()
    );
    assert!(
        !repo
            .set_inventory_summary(
                &owner,
                ImportSource::GoogleDrive,
                first,
                attempt,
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
            attempt,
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
                attempt,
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_retry_by_the_same_process_fences_the_writer_it_replaced(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-retry", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    // A is held mid-upload of the PDF, its row made, nothing stored.
    let a_upload = Pause::on(&writer, "Brief.pdf");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    let review = begin_write(&pool, &a, &owner).await;
    a_upload.reached.notified().await;

    // Meanwhile the run failed (another process adopted it and failed): its
    // lease is gone and its unfinished rows are back to staged.
    sqlx::query!(
        "UPDATE import_run SET status = 'failed', error_kind = 'interrupted', lease_owner = NULL, lease_expires_at = NULL WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_entity SET status = 'staged' WHERE user_id = $1 AND source = 'google_drive' AND status = 'importing'",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();

    // The owner retries the same review through A's own process, which takes
    // the run again; the retry is held reading the PDF, before it records
    // its replacement.
    let retry_read = Pause::on_download(&reader, BRIEF);
    let retry_jobs = TaskTracker::new();
    let retry = a
        .clone()
        .with_job_shutdown(CancellationToken::new(), retry_jobs.clone());
    retry
        .start_workspace_write(
            &owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    retry_read.reached.notified().await;

    // A's upload lands now. Its attempt is not the retry's, however alike
    // the process and the adoption count: it publishes and settles nothing.
    a_upload.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    let (row, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
    assert_eq!(status, "importing");
    assert_eq!(entity, None);
    let first = generation(&pool, row, "").await;
    writer.refresh().await;
    assert!(!writer.documents.lock().unwrap()[&first].ready);

    retry_read.release.notify_one();
    retry_jobs.close();
    retry_jobs.wait().await;
    writer.refresh().await;
    let report = retry
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let second = generation(&pool, row, "generation:1").await;
    let (_, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
    assert_eq!(status, "imported");
    assert_eq!(entity, Some(second.to_string()));
    assert!(writer.documents.lock().unwrap()[&second].ready);
    assert!(in_trash(&pool, first).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failure_is_marked_only_by_the_attempt_holding_the_run(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-mark", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let a_upload = Pause::on(&writer, "Launch plan");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    begin_write(&pool, &a, &owner).await;
    a_upload.reached.notified().await;
    let (row, _, _) = plan_row(&pool, &owner).await;
    let attempt = current_attempt(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);

    // An adoption in flight holds the run row while A marks the row failed:
    // whichever goes first, A's mark finds the run held by another attempt
    // once the adoption commits, and changes nothing.
    let mut adoption = pool.begin().await.unwrap();
    sqlx::query!(
        "UPDATE import_run SET lease_owner = $2, adoptions = adoptions + 1, attempt_id = gen_random_uuid() WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref(),
        Uuid::now_v7()
    )
    .execute(&mut *adoption)
    .await
    .unwrap();
    let marking = tokio::spawn({
        let repo = repo.clone();
        let owner = owner.clone();
        async move {
            repo.fail_drive_row(&owner, attempt, row, "the upload failed")
                .await
        }
    });
    adoption.commit().await.unwrap();
    assert_eq!(marking.await.unwrap().unwrap(), DriveRowFailure::Superseded);
    let (_, status, _) = plan_row(&pool, &owner).await;
    assert_eq!(status, "importing", "the adopter's row stays its own");

    // The attempt holding the run marks it, once.
    let holder = current_attempt(&pool, &owner).await;
    assert_eq!(
        repo.fail_drive_row(&owner, holder, row, "the upload failed")
            .await
            .unwrap(),
        DriveRowFailure::Marked
    );
    assert_eq!(
        repo.fail_drive_row(&owner, holder, row, "the upload failed")
            .await
            .unwrap(),
        DriveRowFailure::NotImporting
    );
    a_upload.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopter_never_creates_where_a_superseded_writer_still_can(pool: PgPool) {
    for a_reserved_first in [false, true] {
        let case = if a_reserved_first {
            "A reserved the free generation before B adopted"
        } else {
            "A was still reading Drive when B adopted"
        };
        let owner = teammate(
            &pool,
            &format!("drive-fence-free-{a_reserved_first}"),
            Uuid::now_v7(),
        )
        .await;
        let reader = Arc::new(reader());
        let writer = Arc::new(Macro::default());
        // A stops while the Doc's first generation is free: reading it from
        // Drive, or about to create it after reserving it.
        let a_read = (!a_reserved_first).then(|| Pause::on_download(&reader, PLAN_DOC));
        let a_create = a_reserved_first.then(|| Pause::before_row(&writer, "Launch plan"));
        let a_jobs = TaskTracker::new();
        let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
        begin_write(&pool, &a, &owner).await;
        match (&a_read, &a_create) {
            (Some(pause), _) | (_, Some(pause)) => pause.reached.notified().await,
            (None, None) => unreachable!(),
        }

        // B adopts and prepares the same Doc, held reading it from Drive.
        let b_read = Pause::on_download(&reader, PLAN_DOC);
        expire_lease(&pool, &owner).await;
        let b_jobs = TaskTracker::new();
        let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
        b.workspace_import_report(&owner, ImportSource::GoogleDrive)
            .await
            .unwrap();
        b_read.reached.notified().await;

        // A goes on first, then B.
        for pause in [&a_read, &a_create].into_iter().flatten() {
            pause.release.notify_one();
        }
        a_jobs.close();
        a_jobs.wait().await;
        b_read.release.notify_one();
        b_jobs.close();
        b_jobs.wait().await;
        writer.refresh().await;

        // B finishes the row in the same run, with one live copy.
        let report = b
            .workspace_import_report(&owner, ImportSource::GoogleDrive)
            .await
            .unwrap();
        assert_eq!(
            report.status,
            Some(RunStatus::Completed),
            "{case}: {report:?}"
        );
        assert!(report.failures.is_empty(), "{case}: {report:?}");
        let (row, status, entity) = plan_row(&pool, &owner).await;
        assert_eq!(status, "imported", "{case}");
        let live = ready_named(&writer, "Launch plan");
        assert_eq!(live.len(), 1, "{case}: {live:?}");
        assert_eq!(entity, Some(live[0].to_string()), "{case}");
        let first = generation(&pool, row, "").await;
        if a_reserved_first {
            // A's copy of the first generation is a Doc, never removed: it
            // stays unpublished beside B's.
            assert_ne!(live[0], first, "{case}");
            assert_eq!(copies_named(&writer, "Launch plan").len(), 2, "{case}");
            assert!(!writer.documents.lock().unwrap()[&first].ready, "{case}");
        } else {
            // A never reserved: B took the first generation itself.
            assert_eq!(live[0], first, "{case}");
        }
    }
}

/// The Ready copies named `name`.
fn ready_named(writer: &Macro, name: &str) -> Vec<Uuid> {
    copies_named(writer, name)
        .into_iter()
        .filter_map(|(id, ready)| ready.then_some(id))
        .collect()
}

/// The live (untrashed) copies named `name` and whether each is Ready.
fn copies_named(writer: &Macro, name: &str) -> Vec<(Uuid, bool)> {
    writer
        .documents
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, made)| made.name == name && !made.trashed)
        .map(|(id, made)| (*id, made.ready))
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_file_the_upload_finalizer_made_ready_first_is_still_imported(pool: PgPool) {
    let owner = teammate(&pool, "drive-finalized", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    // The PDF's bytes land under its ordinary key: the upload finalizer makes
    // it Ready before the import publishes it.
    writer
        .finalized_on_upload
        .lock()
        .unwrap()
        .insert("Brief.pdf".to_owned());

    let report = import(&pool, reader, writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let (row, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
    assert_eq!(status, "imported");
    let first = generation(&pool, row, "").await;
    assert_eq!(entity, Some(first.to_string()));
    assert_eq!(copies_named(&writer, "Brief.pdf"), vec![(first, true)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_copy_made_after_the_adopter_finished_is_trashed_by_its_own_writer(pool: PgPool) {
    let owner = teammate(&pool, "drive-late-copy", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    // A reserves the PDF's first generation and stops before creating it.
    let a_create = Pause::before_row(&writer, "Brief.pdf");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    begin_write(&pool, &a, &owner).await;
    a_create.reached.notified().await;

    // B adopts and finishes everything, cleanup included, before A goes on.
    expire_lease(&pool, &owner).await;
    let b_jobs = TaskTracker::new();
    let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
    b.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_jobs.close();
    b_jobs.wait().await;

    // A creates its copy now, and the upload finalizer makes it Ready at
    // once; A finds the run taken and removes it.
    writer
        .finalized_on_upload
        .lock()
        .unwrap()
        .insert("Brief.pdf".to_owned());
    a_create.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    writer.refresh().await;

    let (row, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
    let first = generation(&pool, row, "").await;
    let second = generation(&pool, row, "generation:1").await;
    assert_eq!(status, "imported");
    assert_eq!(entity, Some(second.to_string()));
    assert!(in_trash(&pool, first).await);
    assert_eq!(copies_named(&writer, "Brief.pdf"), vec![(second, true)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_left_by_a_writer_that_died_after_creating_it_is_kept(pool: PgPool) {
    let owner = teammate(&pool, "drive-swept-copy", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    writer.attach(&pool);
    // A reserves the Doc's first generation and stops before creating it;
    // once it does create it, its process dies before checking its attempt.
    let a_create = Pause::before_row(&writer, "Launch plan");
    let a_shutdown = CancellationToken::new();
    let a_jobs = TaskTracker::new();
    let a = service(&pool, Writer::default(), a_shutdown.clone(), a_jobs.clone())
        .with_drive(reader.clone(), writer.clone())
        .with_import_rollout(Rollout::on());
    begin_write(&pool, &a, &owner).await;
    a_create.reached.notified().await;

    // B adopts, publishes the Doc under the next generation and is held
    // reading the PDF.
    let b_read = Pause::on_download(&reader, BRIEF);
    expire_lease(&pool, &owner).await;
    let b_jobs = TaskTracker::new();
    let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
    b.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_read.reached.notified().await;

    // A creates its copy, and stores its body, after B's cleanup found
    // that generation absent; then A dies.
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), a_shutdown.clone()));
    a_create.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    let (row, _, _) = plan_row(&pool, &owner).await;
    let first = generation(&pool, row, "").await;
    assert_eq!(document_rows(&pool, first).await, 1, "A's copy is there");

    // B finishes; its sweep keeps A's copy (a Doc: nothing proves its
    // body untouched) and the one it linked.
    b_read.release.notify_one();
    b_jobs.close();
    b_jobs.wait().await;
    writer.refresh().await;
    let second = generation(&pool, row, "generation:1").await;
    let (_, status, entity) = plan_row(&pool, &owner).await;
    assert_eq!(status, "imported");
    assert_eq!(entity, Some(second.to_string()));
    assert_eq!(document_rows(&pool, first).await, 1);
    // Nothing stored under its id was touched: its body is still there.
    let made = writer.documents.lock().unwrap()[&first].clone();
    assert!(made.stored && !made.trashed);
    assert!(!writer.orphans.lock().unwrap().contains(&first));
    assert_eq!(ready_named(&writer, "Launch plan"), vec![second]);
}

/// How a late stale copy is found again after the review that wrote it.
#[derive(Debug, Clone, Copy)]
enum LateCleanup {
    /// A later review's write (its sweep when it starts).
    LaterReview,
    /// The stalled-import reaper, with no further import.
    Reaper,
    /// A replan that renews the row (its copy was deleted) and writes it again.
    Renewal,
}

/// A, holding a reserved first generation of the PDF, creates it only after
/// B adopted and finished the whole review, then dies before checking its
/// attempt: a copy nothing in that review will look at again.
async fn leave_a_late_copy(
    pool: &PgPool,
    label: &str,
) -> (MacroUserIdStr<'static>, Arc<Reader>, Arc<Macro>, Service) {
    let owner = teammate(pool, label, Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    writer.attach(pool);
    let a_create = Pause::before_row(&writer, "Brief.pdf");
    let a_shutdown = CancellationToken::new();
    let a_jobs = TaskTracker::new();
    let a = service(pool, Writer::default(), a_shutdown.clone(), a_jobs.clone())
        .with_drive(reader.clone(), writer.clone())
        .with_import_rollout(Rollout::on());
    begin_write(pool, &a, &owner).await;
    a_create.reached.notified().await;

    expire_lease(pool, &owner).await;
    let b_jobs = TaskTracker::new();
    let b = drive_service(pool, reader.clone(), writer.clone(), b_jobs.clone());
    b.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_jobs.close();
    b_jobs.wait().await;

    *writer.stop_after_create.lock().unwrap() = Some(("Brief.pdf".into(), a_shutdown));
    a_create.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    (owner, reader, writer, b)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_late_copy_after_its_review_finished_is_trashed_later(pool: PgPool) {
    for cleanup in [
        LateCleanup::LaterReview,
        LateCleanup::Reaper,
        LateCleanup::Renewal,
    ] {
        let (owner, drive_reader, writer, b) =
            leave_a_late_copy(&pool, &format!("drive-late-{cleanup:?}")).await;
        let (row, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
        let late = generation(&pool, row, "").await;
        let settled = generation(&pool, row, "generation:1").await;
        assert_eq!(status, "imported", "{cleanup:?}");
        assert_eq!(entity, Some(settled.to_string()), "{cleanup:?}");
        assert_eq!(
            document_rows(&pool, late).await,
            1,
            "{cleanup:?}: A's copy is there"
        );

        match cleanup {
            LateCleanup::LaterReview => {
                // Drive gained a Doc since; the next review writes only it.
                let mut later = reader();
                later.inventory.items.push(item(
                    "1DocNotes000000001",
                    "Notes",
                    ItemKind::Document,
                    "application/vnd.google-apps.document",
                    None,
                ));
                later.exports.insert(
                    ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
                    b"# Notes\n".to_vec(),
                );
                let report = import(&pool, Arc::new(later), writer.clone(), &owner).await;
                assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
            }
            LateCleanup::Reaper => b.sweep_round().await,
            LateCleanup::Renewal => {
                // The owner deletes the settled copy and imports again: the
                // row is renewed, and A's copy is carried over for cleanup.
                documents_outbound::import_copies::test_support::remove_row(&pool, settled)
                    .await
                    .unwrap();
                // A planner that checks its copies against the documents
                // table, so the deleted one renews its row.
                let jobs = TaskTracker::new();
                let replan = service(
                    &pool,
                    Writer {
                        target_pool: Some(pool.clone()),
                        ..Writer::default()
                    },
                    CancellationToken::new(),
                    jobs.clone(),
                )
                .with_drive(drive_reader.clone(), writer.clone())
                .with_import_rollout(Rollout::on());
                begin_write(&pool, &replan, &owner).await;
                jobs.close();
                jobs.wait().await;
                let report = replan
                    .workspace_import_report(&owner, ImportSource::GoogleDrive)
                    .await
                    .unwrap();
                assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
                let (renewed, _, _) = ledger_row(&pool, &owner, BRIEF).await;
                assert_ne!(renewed, row, "the row was renewed");
            }
        }
        writer.refresh().await;

        assert!(
            in_trash(&pool, late).await,
            "{cleanup:?}: A's copy is in the trash"
        );
        let (_, status, entity) = ledger_row(&pool, &owner, BRIEF).await;
        assert_eq!(status, "imported", "{cleanup:?}");
        let live = copies_named(&writer, "Brief.pdf");
        assert_eq!(live.len(), 1, "{cleanup:?}: {live:?}");
        assert_eq!(entity, Some(live[0].0.to_string()), "{cleanup:?}");
        assert!(live[0].1, "{cleanup:?}: the linked copy is Ready");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_copy_the_owner_renamed_or_moved_is_never_removed(pool: PgPool) {
    let (owner, _reader, writer, b) = leave_a_late_copy(&pool, "drive-late-touched").await;
    let (row, _, _) = ledger_row(&pool, &owner, BRIEF).await;
    let late = generation(&pool, row, "").await;
    // The owner renames A's copy and moves it to the top.
    documents_outbound::import_copies::test_support::rename_and_move(
        &pool,
        late,
        "Brief (mine)",
        None,
    )
    .await
    .unwrap();

    b.scoped(ImportSource::GoogleDrive)
        .sweep_stale_drive_copies()
        .await;

    assert_eq!(
        document_rows(&pool, late).await,
        1,
        "the owner's copy stays"
    );
    let kept = sqlx::query_scalar!(
        "SELECT COUNT(*) AS \"count!\" FROM import_entity_written WHERE import_id = $1 AND kind = 'stale_copy_kept' AND macro_id = $2",
        row,
        late
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, 1, "it is recorded as the owner's");
    // No further sweep looks at it again.
    let again = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::GoogleDrive)
        .stale_drive_copies(Some(&owner), 50)
        .await
        .unwrap();
    assert!(again.iter().all(|copy| copy.document != late), "{again:?}");
    let _ = writer;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trashed_late_pdf_keeps_its_highlights_and_can_be_restored(pool: PgPool) {
    let (owner, _reader, writer, b) = leave_a_late_copy(&pool, "drive-late-highlight").await;
    let (row, _, _) = ledger_row(&pool, &owner, BRIEF).await;
    let late = generation(&pool, row, "").await;
    // The finalizer makes A's late upload Ready, and the owner highlights a
    // passage in it: an edit that adds no version.
    documents_outbound::import_copies::test_support::finalize_upload(&pool, late)
        .await
        .unwrap();
    let highlight =
        documents_outbound::import_copies::test_support::highlight(&pool, late, owner.as_ref())
            .await
            .unwrap();

    b.sweep_round().await;

    assert!(
        in_trash(&pool, late).await,
        "the stale copy is in the trash"
    );
    assert!(
        documents_outbound::import_copies::test_support::highlight_saved(&pool, highlight)
            .await
            .unwrap(),
        "its highlight and rectangle are kept"
    );
    documents_outbound::import_copies::test_support::restore(&pool, late)
        .await
        .unwrap();
    assert!(!in_trash(&pool, late).await, "the owner restores it");
    assert!(
        documents_outbound::import_copies::test_support::highlight_saved(&pool, highlight)
            .await
            .unwrap()
    );
    let _ = writer;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_file_the_owner_saved_again_is_never_removed(pool: PgPool) {
    let (owner, _reader, writer, b) = leave_a_late_copy(&pool, "drive-late-saved").await;
    let (row, _, _) = ledger_row(&pool, &owner, BRIEF).await;
    let late = generation(&pool, row, "").await;
    // The owner opens A's copy and saves an edit: a second version under
    // the same id, name and folder.
    documents_outbound::import_copies::test_support::save_version(
        &pool,
        late,
        model_file_type::FileType::Pdf,
        b"%PDF-1.7 annotated",
    )
    .await
    .unwrap();

    b.sweep_round().await;

    assert_eq!(
        document_rows(&pool, late).await,
        1,
        "the owner's edit stays"
    );
    let kept = sqlx::query_scalar!(
        "SELECT COUNT(*) AS \"count!\" FROM import_entity_written WHERE import_id = $1 AND kind = 'stale_copy_kept' AND macro_id = $2",
        row,
        late
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, 1, "it is recorded as the owner's");
    let _ = writer;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reaper_round_reaches_a_stale_copy_behind_a_batch_of_copies_that_must_wait(pool: PgPool) {
    // Another owner, earlier in every order, has more recent reservations
    // than a batch holds whose copies were never created: each must wait
    // out its hour.
    let (waiting_owner, _, _, _) = leave_a_late_copy(&pool, "drive-late-waiting").await;
    let (waiting_row, _, _) = ledger_row(&pool, &waiting_owner, BRIEF).await;
    sqlx::query!(
        r#"
        INSERT INTO import_entity_written (import_id, kind, object, macro_id, fingerprint, created_at)
        SELECT $1, 'document', 'generation:' || (100 + n), gen_random_uuid(),
               '{"name": "Brief.pdf", "folder": null, "content": "0"}'::jsonb,
               NOW() - interval '30 minutes'
        FROM generate_series(1, $2::int) AS n
        "#,
        waiting_row,
        250,
    )
    .execute(&pool)
    .await
    .unwrap();
    let (owner, _reader, writer, b) = leave_a_late_copy(&pool, "drive-late-behind").await;
    let (row, _, _) = ledger_row(&pool, &owner, BRIEF).await;
    let late = generation(&pool, row, "").await;

    b.sweep_round().await;

    assert!(
        in_trash(&pool, late).await,
        "one round trashes the copy behind them"
    );
    let _ = writer;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_writer_keeps_its_copy_while_the_adopter_has_only_reserved(pool: PgPool) {
    let owner = teammate(&pool, "drive-reserved-only", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    // A creates the Doc and is held mid-upload (its row made, content not
    // stored yet).
    let a_upload = Pause::on(&writer, "Launch plan");
    let a_jobs = TaskTracker::new();
    let a = drive_service(&pool, reader.clone(), writer.clone(), a_jobs.clone());
    begin_write(&pool, &a, &owner).await;
    a_upload.reached.notified().await;

    // B adopts, reserves the next generation, then fails to create it, and
    // its write ends.
    writer
        .failing_creates
        .lock()
        .unwrap()
        .insert("Launch plan".to_owned());
    expire_lease(&pool, &owner).await;
    let b_jobs = TaskTracker::new();
    let b = drive_service(&pool, reader.clone(), writer.clone(), b_jobs.clone());
    b.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_jobs.close();
    b_jobs.wait().await;
    let (row, status, _) = plan_row(&pool, &owner).await;
    assert_ne!(status, "imported", "B never settled the Doc");
    generation(&pool, row, "generation:1").await;

    // A's upload lands and A finds the run taken: B has no settled copy, so
    // A's copy, the only durable one, stays.
    a_upload.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    let first = generation(&pool, row, "").await;
    assert_eq!(document_rows(&pool, first).await, 1, "A's copy stays");

    // A later approval publishes a copy. A's is a Doc, never removed: it
    // stays, unpublished.
    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    writer.refresh().await;
    let (_, status, entity) = plan_row(&pool, &owner).await;
    assert_eq!(status, "imported");
    let live = ready_named(&writer, "Launch plan");
    assert_eq!(live.len(), 1, "{live:?}");
    assert_ne!(live[0], first);
    assert_eq!(entity, Some(live[0].to_string()));
    assert_eq!(document_rows(&pool, first).await, 1, "A's copy stays");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_another_attempt_took_over_stages_nothing_and_leaves_the_run_to_it(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-plan-handover", Uuid::now_v7()).await;
    let listing = Arc::new(Pause::default());
    let reader = reader();
    *reader.listing_pause.lock().unwrap() = Some(listing.clone());
    let writer = Arc::new(Macro::default());
    let jobs = TaskTracker::new();
    let a = drive_service(&pool, Arc::new(reader), writer, jobs.clone());
    a.prepare_workspace_import(&owner, ImportSource::GoogleDrive, None, Duration::ZERO)
        .await
        .unwrap();
    listing.reached.notified().await;

    // While A lists My Drive, another process adopts the run and starts its
    // own plan (before its heartbeat could tell A).
    let adopter = Uuid::now_v7();
    let adopter_plan = Uuid::now_v7();
    sqlx::query!(
        "UPDATE import_run SET lease_owner = $2, attempt_id = $3, plan_summary = jsonb_build_object('plan', $3::uuid) WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref(),
        adopter,
        adopter_plan,
    )
    .execute(&pool)
    .await
    .unwrap();
    listing.release.notify_one();
    jobs.close();
    jobs.wait().await;

    // A staged none of its rows over the adopter's plan and left the run
    // planning, held by the adopter.
    let staged = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM import_entity WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(staged, Some(0));
    let run = sqlx::query!(
        r#"SELECT status::text AS "status!", lease_owner FROM import_run WHERE user_id = $1 AND source = 'google_drive'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run.status, "running");
    assert_eq!(run.lease_owner, Some(adopter));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_another_plan_replaced_stages_nothing(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-stage", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone());
    let instance = Uuid::now_v7();
    let held = RunLease {
        owner: instance,
        epoch: 0,
        review: None,
        attempt: Uuid::now_v7(),
    };
    let attempt = RunAttempt(held.attempt);
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status, lease_owner, lease_expires_at, attempt_id) VALUES ($1, 'google_drive', 'running', $2, NOW() + interval '30 seconds', $3)",
        owner.as_ref(),
        instance,
        held.attempt
    )
    .execute(&pool)
    .await
    .unwrap();
    let row = |foreign_id: &str| import_core::ports::PlanRow {
        kind: ImportKind::DriveDocument,
        foreign_id: foreign_id.to_owned(),
        parent_foreign_id: None,
        metadata: serde_json::json!({ "plan": { "title": foreign_id } }),
    };
    let first = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, held, first)
            .await
            .unwrap()
    );
    let second = Uuid::now_v7();
    assert!(
        repo.begin_plan_summary(&owner, ImportSource::GoogleDrive, held, second)
            .await
            .unwrap()
    );
    let newer = repo
        .replace_drive_plan(
            &owner,
            ImportSource::GoogleDrive,
            second,
            attempt,
            &[row("1DocNewer000000001")],
        )
        .await
        .unwrap();
    assert_eq!(newer.map(|rows| rows.len()), Some(1));

    // The replaced plan stages nothing and drops none of the newer rows.
    let older = repo
        .replace_drive_plan(
            &owner,
            ImportSource::GoogleDrive,
            first,
            attempt,
            &[row("1DocOlder000000001")],
        )
        .await
        .unwrap();
    assert!(older.is_none());
    let staged = sqlx::query_scalar!(
        "SELECT foreign_id FROM import_entity WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(staged, ["1DocNewer000000001"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_superseded_writer_never_ends_the_run_its_adopter_holds(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-end", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    // The same process holds the run again under the same lease epoch (a
    // retry reset the adoption count), so only the attempt tells the
    // superseded writer from the one holding the run now.
    let instance = Uuid::now_v7();
    let lease = |attempt| RunLease {
        owner: instance,
        epoch: 0,
        review: None,
        attempt,
    };
    let writer = lease(Uuid::now_v7());
    let adopter = lease(Uuid::now_v7());
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status, attempt_id, lease_owner, lease_expires_at) VALUES ($1, 'google_drive', 'importing', $2, $3, NOW() + interval '30 seconds')",
        owner.as_ref(),
        adopter.attempt,
        instance
    )
    .execute(&pool)
    .await
    .unwrap();
    let end = |attempt| {
        repo.transition_reviewed_run(
            &owner,
            &[RunStatus::Importing, RunStatus::Dismissed],
            RunStatus::Completed,
            None,
            None,
            Some(attempt),
            |_| None,
        )
    };

    // The superseded writer's end changes nothing.
    assert!(end(writer).await.unwrap().is_none());
    let status = || {
        sqlx::query_scalar!(
            r#"SELECT status::text AS "status!" FROM import_run WHERE user_id = $1 AND source = 'google_drive'"#,
            owner.as_ref()
        )
        .fetch_one(&pool)
    };
    assert_eq!(status().await.unwrap(), "importing");
    // A cancelled run still settles, whoever ends it.
    sqlx::query!(
        "UPDATE import_run SET status = 'dismissed' WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        end(writer).await.unwrap().map(|run| run.status),
        Some(RunStatus::Dismissed)
    );
    // The attempt holding the run ends it.
    sqlx::query!(
        "UPDATE import_run SET status = 'importing', lease_owner = $2 WHERE user_id = $1 AND source = 'google_drive'",
        owner.as_ref(),
        instance
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        end(adopter).await.unwrap().map(|run| run.status),
        Some(RunStatus::Completed)
    );
}

/// What `owner`'s Drive run says now: status, plan marker and totals, scan
/// progress, lease and attempt.
async fn run_state(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> serde_json::Value {
    sqlx::query_scalar!(
        r#"SELECT jsonb_build_object('status', status::text, 'summary', plan_summary,
                  'pages', scanned_pages, 'sources', scanned_data_sources,
                  'owner', lease_owner, 'attempt', attempt_id, 'adoptions', adoptions)
           AS "state!"
           FROM import_run WHERE user_id = $1 AND source = 'google_drive'"#,
        owner.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// How many Drive ledger rows `owner` has.
async fn ledger_rows(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM import_entity WHERE user_id = $1 AND source = 'google_drive'"#,
        owner.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The agent session notifications a run's transitions produced.
#[derive(Default)]
struct Produced(Mutex<Vec<PendingNotification>>);

impl NotificationWriter<PgConnection> for Produced {
    fn produce<'a>(
        &'a self,
        _: &'a mut PgConnection,
        notification: &'a PendingNotification,
    ) -> NotificationFuture<'a, ()> {
        self.0.lock().unwrap().push(notification.clone());
        Box::pin(async { Ok(()) })
    }
}

/// A Drive service whose run transitions tell `produced`, whose rollout is
/// `rollout`, and whose state-change nudges go to `notify`.
fn observed_drive_service(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    tracker: TaskTracker,
    produced: &Arc<Produced>,
    rollout: Arc<Rollout>,
    notify: Option<import_core::service::ImportNotify>,
) -> Service {
    writer.attach(pool);
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()).with_session_notifications(Arc::clone(produced) as _),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(CancellationToken::new(), tracker)
    .with_drive(reader, writer)
    .with_import_rollout(rollout);
    match notify {
        Some(notify) => service.with_notifier(notify),
        None => service,
    }
}

/// While A plans `owner`'s Drive (held where `a_reader` pauses), its lease
/// lapses and B adopts the run, B held before its plan starts. Returns B,
/// its jobs and the pause holding it.
async fn adopt_while_planning(
    pool: &PgPool,
    writer: &Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
    produced: &Arc<Produced>,
) -> (Service, TaskTracker, Arc<Pause>) {
    expire_lease(pool, owner).await;
    let (rollout, b_start) = Rollout::on_pausing();
    let b_jobs = TaskTracker::new();
    let b = observed_drive_service(
        pool,
        Arc::new(reader()),
        writer.clone(),
        b_jobs.clone(),
        produced,
        rollout,
        None,
    );
    b.workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    b_start.reached.notified().await;
    (b, b_jobs, b_start)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_planner_whose_run_was_adopted_changes_nothing_before_the_adopter_starts(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-plan-adopted", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let produced = Arc::new(Produced::default());
    // A has started its plan and is listing My Drive.
    let listing = Arc::new(Pause::default());
    let a_reader = reader();
    *a_reader.listing_pause.lock().unwrap() = Some(listing.clone());
    let a_jobs = TaskTracker::new();
    let a = observed_drive_service(
        &pool,
        Arc::new(a_reader),
        writer.clone(),
        a_jobs.clone(),
        &produced,
        Rollout::on(),
        None,
    );
    a.prepare_workspace_import(&owner, ImportSource::GoogleDrive, None, Duration::ZERO)
        .await
        .unwrap();
    listing.reached.notified().await;

    // B adopts the run (a new lease and attempt) but has not started its
    // own plan, so the run still carries A's plan marker.
    let (b, b_jobs, b_start) = adopt_while_planning(&pool, &writer, &owner, &produced).await;
    let adopted = run_state(&pool, &owner).await;

    // A finishes listing: it records no progress, stages no rows and
    // writes no totals, and leaves the run as B adopted it.
    listing.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    assert_eq!(ledger_rows(&pool, &owner).await, 0);
    assert_eq!(run_state(&pool, &owner).await, adopted);

    // B plans as usual.
    b_start.release.notify_one();
    b_jobs.close();
    b_jobs.wait().await;
    let report = b
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Ready), "{report:?}");
    assert!(ledger_rows(&pool, &owner).await > 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_planner_that_finished_after_adoption_never_ends_the_adopters_run(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-plan-end", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let produced = Arc::new(Produced::default());
    // A is held right after it staged its plan and wrote its totals, before
    // it ends the plan.
    let totals = Arc::new(Pause::default());
    let notify: import_core::service::ImportNotify = {
        let pool = pool.clone();
        let totals = totals.clone();
        let held = Arc::new(std::sync::atomic::AtomicBool::new(false));
        Arc::new(move |user: MacroUserIdStr<'static>| {
            let pool = pool.clone();
            let totals = totals.clone();
            let held = held.clone();
            Box::pin(async move {
                let written = sqlx::query_scalar!(
                    r#"SELECT (plan_summary - 'plan') <> '{}'::jsonb AS "written!" FROM import_run WHERE user_id = $1 AND source = 'google_drive' AND plan_summary IS NOT NULL"#,
                    user.as_ref()
                )
                .fetch_optional(&pool)
                .await
                .unwrap()
                .unwrap_or(false);
                if written && !held.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    totals.reached.notify_one();
                    totals.release.notified().await;
                }
            })
        })
    };
    // A lists only once its review is presented, so the presenting call's
    // own nudge never reaches the hold.
    let listing = Arc::new(Pause::default());
    let a_reader = reader();
    *a_reader.listing_pause.lock().unwrap() = Some(listing.clone());
    let a_jobs = TaskTracker::new();
    let a = observed_drive_service(
        &pool,
        Arc::new(a_reader),
        writer.clone(),
        a_jobs.clone(),
        &produced,
        Rollout::on(),
        Some(notify),
    );
    a.prepare_workspace_import(&owner, ImportSource::GoogleDrive, None, Duration::ZERO)
        .await
        .unwrap();
    listing.reached.notified().await;
    present(&pool, &a, &owner).await;
    listing.release.notify_one();
    totals.reached.notified().await;
    let staged = ledger_rows(&pool, &owner).await;
    assert!(staged > 0);

    let (b, b_jobs, b_start) = adopt_while_planning(&pool, &writer, &owner, &produced).await;
    let adopted = run_state(&pool, &owner).await;

    // A ends its plan as a success: the run stays B's, still planning, and
    // no one hears the plan is ready.
    totals.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    assert_eq!(run_state(&pool, &owner).await, adopted);
    assert!(produced.0.lock().unwrap().is_empty());

    // B's own plan ends it, and the session hears of that one.
    b_start.release.notify_one();
    b_jobs.close();
    b_jobs.wait().await;
    let report = b
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Ready), "{report:?}");
    assert_eq!(produced.0.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_planner_that_failed_after_adoption_never_fails_the_adopters_run(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-plan-fail", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let produced = Arc::new(Produced::default());
    // A is listing My Drive, which then fails.
    let listing = Arc::new(Pause::default());
    let mut a_reader = reader();
    a_reader.listing_error = Some(|| DriveError::Unavailable);
    *a_reader.listing_pause.lock().unwrap() = Some(listing.clone());
    let a_jobs = TaskTracker::new();
    let a = observed_drive_service(
        &pool,
        Arc::new(a_reader),
        writer.clone(),
        a_jobs.clone(),
        &produced,
        Rollout::on(),
        None,
    );
    a.prepare_workspace_import(&owner, ImportSource::GoogleDrive, None, Duration::ZERO)
        .await
        .unwrap();
    present(&pool, &a, &owner).await;
    listing.reached.notified().await;

    let (b, b_jobs, b_start) = adopt_while_planning(&pool, &writer, &owner, &produced).await;
    let adopted = run_state(&pool, &owner).await;

    // A's plan fails: the run stays B's and planning.
    listing.release.notify_one();
    a_jobs.close();
    a_jobs.wait().await;
    assert_eq!(run_state(&pool, &owner).await, adopted);
    assert!(produced.0.lock().unwrap().is_empty());

    b_start.release.notify_one();
    b_jobs.close();
    b_jobs.wait().await;
    let report = b
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Ready), "{report:?}");
    assert_eq!(produced.0.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_renewal_by_a_plan_whose_run_was_adopted_is_refused(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-renewal", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let adopter = RunAttempt(Uuid::now_v7());
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status, attempt_id) VALUES ($1, 'google_drive', 'running', $2)",
        owner.as_ref(),
        adopter.0
    )
    .execute(&pool)
    .await
    .unwrap();
    let row = Uuid::now_v7();
    let copy = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO import_entity (id, user_id, source, kind, foreign_id, status, initiator, metadata, entity_id, entity_type)
           VALUES ($1, $2, 'google_drive', 'drive_document', '1DocGone000000001', 'imported', 'chat', '{}'::jsonb, $3, 'document')"#,
        row,
        owner.as_ref(),
        copy.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();
    let copy = copy.to_string();
    let renew = |fence| {
        repo.renew_deleted_copy(&owner, row, &copy, None, Some(fence), || async { Ok(true) })
    };

    // The superseded plan's renewal changes nothing.
    assert!(matches!(
        renew(RunAttempt(Uuid::now_v7())).await,
        Err(ImportError::Superseded)
    ));
    assert_eq!(
        sqlx::query_scalar!("SELECT COUNT(*) AS \"count!\" FROM import_entity WHERE id = $1 AND status = 'imported'", row)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    // The attempt holding the run renews it.
    assert!(renew(adopter).await.unwrap());
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) AS \"count!\" FROM import_entity WHERE id = $1",
            row
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        0
    );
}

/// A run held by `attempt` of `instance`, planning `plan`.
async fn planning_run(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    instance: Uuid,
    attempt: Uuid,
    plan: Uuid,
) {
    sqlx::query!(
        r#"INSERT INTO import_run (user_id, source, status, lease_owner, lease_expires_at, attempt_id, plan_summary)
           VALUES ($1, 'google_drive', 'running', $2, NOW() + interval '30 seconds', $3, jsonb_build_object('plan', $4::uuid))"#,
        owner.as_ref(),
        instance,
        attempt,
        plan
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The backend waiting for a lock `holder` holds, once there is one.
/// PostgreSQL announces no lock wait, so this reads `pg_blocking_pids`
/// until one appears, within a bound.
async fn blocked_behind(pool: &PgPool, holder: i32) -> i32 {
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let waiting = sqlx::query_scalar!(
                r#"SELECT pid AS "pid!" FROM pg_stat_activity
                   WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid))"#,
                holder
            )
            .fetch_optional(pool)
            .await
            .unwrap();
            if let Some(waiting) = waiting {
                return waiting;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a statement waits behind the lock holder")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_renewal_carrying_a_stale_copy_holds_the_run_before_staging_can_reach_its_row(
    pool: PgPool,
) {
    let owner = teammate(&pool, "drive-fence-lock-order", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let (instance, attempt, plan) = (Uuid::now_v7(), RunAttempt(Uuid::now_v7()), Uuid::now_v7());
    planning_run(&pool, &owner, instance, attempt.0, plan).await;
    // An imported Doc whose copy is gone, with an earlier generation's copy
    // still unresolved: the renewal carries that marker over and flags the
    // run for the stale-copy sweep, so it writes the run as well as the row.
    let (row, copy, earlier) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query!(
        r#"INSERT INTO import_entity (id, user_id, source, kind, foreign_id, status, initiator, metadata, entity_id, entity_type)
           VALUES ($1, $2, 'google_drive', 'drive_document', '1DocRaced00000001', 'imported', 'chat', '{"plan": {"title": "Raced"}}'::jsonb, $3, 'md')"#,
        row,
        owner.as_ref(),
        copy.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO import_entity_written (import_id, kind, object, macro_id, fingerprint)
           VALUES ($1, 'document', 'generation:1', $2, '{"name": "Raced"}'::jsonb)"#,
        row,
        earlier
    )
    .execute(&pool)
    .await
    .unwrap();

    // Another transaction holds the ledger row before the renewal starts,
    // so the renewal stops at its ledger lock and shows what it holds there.
    let mut ledger = pool.begin().await.unwrap();
    sqlx::query!("SELECT id FROM import_entity WHERE id = $1 FOR UPDATE", row)
        .fetch_one(&mut *ledger)
        .await
        .unwrap();
    let ledger_holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *ledger)
        .await
        .unwrap();
    let renewal = tokio::spawn({
        let (repo, owner) = (repo.clone(), owner.clone());
        async move {
            repo.renew_deleted_copy(
                &owner,
                row,
                &copy.to_string(),
                None,
                Some(attempt),
                || async { Ok(true) },
            )
            .await
        }
    });
    let renewing = blocked_behind(&pool, ledger_holder).await;

    // Waiting for the row, it holds the run already: it never waits for the
    // run while holding the row, the reverse of staging's order.
    let mut probe = pool.begin().await.unwrap();
    let run = sqlx::query!(
        "SELECT 1 AS one FROM import_run WHERE user_id = $1 AND source = 'google_drive' FOR UPDATE NOWAIT",
        owner.as_ref()
    )
    .fetch_optional(&mut *probe)
    .await;
    assert!(
        matches!(
            &run,
            Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("55P03")
        ),
        "the renewal holds the run while it waits for the row: {run:?}"
    );
    drop(probe);

    // The same plan stages the item meanwhile: it waits for the run the
    // renewal holds, never for the row first.
    let staging = tokio::spawn({
        let (repo, owner) = (repo.clone(), owner.clone());
        async move {
            repo.replace_drive_plan(
                &owner,
                ImportSource::GoogleDrive,
                plan,
                attempt,
                &[import_core::ports::PlanRow {
                    kind: ImportKind::DriveDocument,
                    foreign_id: "1DocRaced00000001".to_owned(),
                    parent_foreign_id: None,
                    metadata: serde_json::json!({ "plan": { "title": "Raced" } }),
                }],
            )
            .await
        }
    });
    blocked_behind(&pool, renewing).await;
    ledger.rollback().await.unwrap();
    let bound = Duration::from_secs(30);
    let renewed = tokio::time::timeout(bound, renewal)
        .await
        .expect("the renewal finishes")
        .unwrap();
    assert!(renewed.unwrap(), "the renewal commits");
    let staged = tokio::time::timeout(bound, staging)
        .await
        .expect("staging finishes")
        .unwrap()
        .unwrap();
    assert_eq!(staged.map(|rows| rows.len()), Some(1));
    let renewed_row = sqlx::query!(
        r#"SELECT entity.status, entity.id AS "id!",
                  (SELECT COUNT(*) FROM import_entity_written AS written
                   WHERE written.import_id = entity.id AND written.kind = 'stale_copy' AND written.macro_id = $2) AS "carried!",
                  (SELECT stale_sweep FROM import_run WHERE user_id = $1 AND source = 'google_drive') AS "sweep!"
           FROM import_entity AS entity
           WHERE entity.user_id = $1 AND entity.source = 'google_drive' AND entity.foreign_id = '1DocRaced00000001'"#,
        owner.as_ref(),
        earlier
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(renewed_row.status, "staged");
    assert_ne!(renewed_row.id, row, "a fresh generation");
    assert_eq!(renewed_row.carried, 1);
    assert!(renewed_row.sweep);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_its_own_process_adopted_again_cannot_begin(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-begin", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let (instance, plan) = (Uuid::now_v7(), Uuid::now_v7());
    let stale = RunLease {
        owner: instance,
        epoch: 0,
        review: None,
        attempt: Uuid::now_v7(),
    };
    planning_run(&pool, &owner, instance, stale.attempt, plan).await;
    // The same process adopts its run again: same lease owner, new attempt.
    expire_lease(&pool, &owner).await;
    let adopted = repo
        .adopt_stalled_runs(
            Some(&owner),
            instance,
            Duration::from_secs(30),
            Duration::from_secs(90),
            10,
        )
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1);
    let before = run_state(&pool, &owner).await;

    // The earlier attempt's plan starts nothing: the run keeps its marker.
    assert!(
        !repo
            .begin_plan_summary(&owner, ImportSource::GoogleDrive, stale, Uuid::now_v7())
            .await
            .unwrap()
    );
    assert_eq!(run_state(&pool, &owner).await, before);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_whose_run_was_adopted_writes_no_totals_under_its_own_marker(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-totals", Uuid::now_v7()).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let (instance, stale, plan) = (Uuid::now_v7(), RunAttempt(Uuid::now_v7()), Uuid::now_v7());
    planning_run(&pool, &owner, instance, stale.0, plan).await;
    // Another process adopts the run before planning again, so the run
    // still carries the old plan's marker.
    expire_lease(&pool, &owner).await;
    let adopted = repo
        .adopt_stalled_runs(
            Some(&owner),
            Uuid::now_v7(),
            Duration::from_secs(30),
            Duration::from_secs(90),
            10,
        )
        .await
        .unwrap();
    assert_eq!(adopted.len(), 1);
    let before = run_state(&pool, &owner).await;
    assert_eq!(before["summary"]["plan"], plan.to_string());

    assert!(
        !repo
            .set_inventory_summary(
                &owner,
                ImportSource::GoogleDrive,
                plan,
                stale,
                serde_json::json!({ "outsideMyDrive": 3, "alreadyImported": 1 }),
            )
            .await
            .unwrap()
    );
    assert_eq!(run_state(&pool, &owner).await, before);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_copy_whose_content_failed_after_it_was_inspected_is_never_published(pool: PgPool) {
    let owner = teammate(&pool, "drive-fence-failed", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let upload = Pause::on(&writer, "Launch plan");
    let jobs = TaskTracker::new();
    let service = drive_service(&pool, Arc::new(reader()), writer.clone(), jobs.clone());
    begin_write(&pool, &service, &owner).await;
    upload.reached.notified().await;
    let (row, _, _) = plan_row(&pool, &owner).await;
    let copy = generation(&pool, row, "").await;
    let attempt = current_attempt(&pool, &owner).await;
    // The copy's content fails for good after the write chose to publish it.
    sqlx::query!(
        r#"UPDATE "Document" SET "contentState" = 'failed', "contentFailure" = 'damaged' WHERE id = $1"#,
        copy.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();

    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::GoogleDrive);
    let published = repo
        .publish_drive_copy(
            &owner,
            attempt,
            &DriveCopy {
                row,
                document: copy,
                entity_type: "md",
                publish: true,
                location: documents_core::content::DocumentContentLocation::SyncService,
            },
        )
        .await;
    assert!(
        matches!(published, Ok(false)),
        "refused, not an error: {published:?}"
    );
    let document = sqlx::query!(
        r#"SELECT "contentState" AS state, "contentFailure" AS failure FROM "Document" WHERE id = $1"#,
        copy.to_string()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (document.state.as_str(), document.failure.as_deref()),
        ("failed", Some("damaged"))
    );
    let (_, status, entity) = plan_row(&pool, &owner).await;
    assert_eq!((status.as_str(), entity), ("importing", None));
}
