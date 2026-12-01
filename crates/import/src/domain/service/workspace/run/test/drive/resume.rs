//! Interrupted writes: adoption, unfinished copies, settlement failures and unclaimed approvals.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_cut_short_by_shutdown_is_finished_by_the_next_process_without_duplicates(
    pool: PgPool,
) {
    let owner = teammate(&pool, "drive-handover", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    let tracker = TaskTracker::new();
    writer.attach(&pool);
    let first = service(&pool, Writer::default(), shutdown, tracker.clone())
        .with_drive(reader.clone(), writer.clone())
        .with_import_rollout(Rollout::on());
    first
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(&pool, &first, &owner).await;
    first
        .start_workspace_write(
            &owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    // The first process made the folders and the Doc, then stopped.
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 1);

    // The next process adopts the run on a report read and finishes it.
    let tracker = TaskTracker::new();
    let next = drive_service(&pool, reader, writer.clone(), tracker.clone());
    next.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = next
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    // Folders resumed through their markers, the Doc through its id.
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_whose_content_was_never_written_is_written_again_on_resume(pool: PgPool) {
    let owner = teammate(&pool, "drive-doc-pending", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_before_store.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    assert!(!writer.made("Launch plan").ready);
    assert!(!writer.made("Launch plan").stored);

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let doc = writer.made("Launch plan");
    assert!(doc.ready);
    assert!(doc.body.starts_with(b"# Launch plan"));
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_file_whose_upload_never_finished_is_written_again_on_resume(pool: PgPool) {
    let owner = teammate(&pool, "drive-file-pending", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_before_store.lock().unwrap() = Some(("Brief.pdf".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    assert!(!writer.made("Brief.pdf").ready);

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let file = writer.made("Brief.pdf");
    assert!(file.ready);
    assert_eq!(file.body, b"%PDF\xff\x00");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_finished_before_the_stop_is_settled_without_reading_drive(pool: PgPool) {
    let owner = teammate(&pool, "drive-doc-done", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    // Its content is stored; only its publication waits for the settlement.
    assert!(!writer.made("Launch plan").ready);
    assert!(writer.made("Launch plan").stored);
    // Drive can no longer give the Doc.
    reader
        .failing
        .lock()
        .unwrap()
        .insert("1DocPlan00000000001".to_owned());
    let fetched_before = reader.fetched.lock().unwrap().len();

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    assert!(
        !reader.fetched.lock().unwrap()[fetched_before..]
            .contains(&"1DocPlan00000000001".to_owned())
    );
    assert!(writer.made("Launch plan").ready);
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_resumed_write_that_never_claimed_its_rows_fails_instead_of_completing(pool: PgPool) {
    let owner = teammate(&pool, "drive-unclaimed", Uuid::now_v7()).await;
    let service = drive_service(
        &pool,
        Arc::new(reader()),
        Arc::new(Macro::default()),
        TaskTracker::new(),
    );
    service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(&pool, &service, &owner).await;

    // The write was admitted, then its process died before claiming a row.
    let written = service
        .scoped(ImportSource::GoogleDrive)
        .write_drive(
            &owner,
            review,
            &crate::domain::service::workspace::run::JobControl::new(CancellationToken::new()),
        )
        .await;

    assert!(
        matches!(written, Err(ImportError::WriteNeverStarted)),
        "{written:?}"
    );
    let error = written.unwrap_err();
    assert_eq!(
        crate::domain::service::notion_workspace::failure_kind(&error),
        RunErrorKind::Interrupted
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_copy_whose_row_could_not_be_marked_is_settled_later_never_copied_twice(pool: PgPool) {
    let owner = teammate(&pool, "drive-settle-failed", Uuid::now_v7()).await;
    // Marking the Doc imported fails once, after its copy is made.
    for statement in [
        "CREATE SEQUENCE drive_settle_failures",
        r#"CREATE FUNCTION drive_fail_settling_once() RETURNS trigger AS $$
           BEGIN
             IF NEW.status = 'imported' AND OLD.status = 'importing'
                AND NEW.foreign_id = '1DocPlan00000000001'
                AND nextval('drive_settle_failures') = 1 THEN
               RAISE EXCEPTION 'the ledger is unavailable';
             END IF;
             RETURN NEW;
           END $$ LANGUAGE plpgsql"#,
        "CREATE TRIGGER drive_fail_settling_once BEFORE UPDATE ON import_entity FOR EACH ROW EXECUTE FUNCTION drive_fail_settling_once()",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.unwrap();
    }
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());

    let first = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(first.failures.len(), 1, "{first:?}");
    assert_eq!(first.failures[0].title, "Launch plan");
    // Reported as a copy that is present, not a failed save.
    assert_eq!(
        first.failures[0].reason.as_deref(),
        Some(crate::domain::service::drive_workspace::COPY_NOT_RECORDED),
        "{first:?}"
    );
    let fetched = reader.fetched.lock().unwrap().len();

    let second = import(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(second.status, Some(RunStatus::Completed), "{second:?}");
    assert!(second.failures.is_empty(), "{second:?}");
    let copies = writer
        .documents
        .lock()
        .unwrap()
        .values()
        .filter(|made| made.name == "Launch plan")
        .count();
    assert_eq!(copies, 1);
    // Settled from the copy already made; Drive was not read again.
    assert_eq!(reader.fetched.lock().unwrap().len(), fetched);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_stored_but_never_marked_ready_is_finished_in_place_whatever_drive_says(
    pool: PgPool,
) {
    for (case, unavailable) in [
        ("gone", (|| DriveError::NotFound) as fn() -> DriveError),
        ("grant", || DriveError::AccessLost),
        ("export", || DriveError::ExportTooLarge),
    ] {
        let owner = teammate(&pool, &format!("drive-doc-stored-{case}"), Uuid::now_v7()).await;
        let reader = Arc::new(reader());
        let writer = Arc::new(Macro::default());
        let shutdown = CancellationToken::new();
        *writer.stop_before_ready.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
        write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
        let stored = writer.made("Launch plan");
        assert!(!stored.ready && stored.stored, "{case}");
        // Drive can no longer give the Doc.
        reader
            .errors
            .lock()
            .unwrap()
            .insert("1DocPlan00000000001".to_owned(), unavailable);
        let fetched_before = reader.fetched.lock().unwrap().len();

        let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

        let doc = writer.made("Launch plan");
        assert!(doc.ready, "{case}: {report:?}");
        assert_eq!(doc.body, stored.body, "{case}: the stored content is kept");
        assert!(
            !reader.fetched.lock().unwrap()[fetched_before..]
                .contains(&"1DocPlan00000000001".to_owned()),
            "{case}"
        );
        assert!(
            !report
                .failures
                .iter()
                .any(|failure| failure.title == "Launch plan"),
            "{case}: {report:?}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unfinished_copy_is_kept_until_drive_gives_its_replacement(pool: PgPool) {
    // The row the attempt made, or only the content it stored for a row the
    // document creator then removed.
    for orphaned in [false, true] {
        let owner = teammate(
            &pool,
            &format!("drive-doc-unfinished-kept-{orphaned}"),
            Uuid::now_v7(),
        )
        .await;
        let reader = Arc::new(reader());
        let writer = Arc::new(Macro::default());
        let shutdown = CancellationToken::new();
        *writer.stop_before_store.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
        write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
        let id = writer
            .documents
            .lock()
            .unwrap()
            .iter()
            .find(|(_, made)| made.name == "Launch plan")
            .map(|(id, _)| *id)
            .unwrap();
        if orphaned {
            writer.orphan(id).await;
        }
        reader
            .errors
            .lock()
            .unwrap()
            .insert("1DocPlan00000000001".to_owned(), || DriveError::NotFound);

        let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

        // The read failed, so nothing was removed: the row fails and waits.
        if orphaned {
            assert!(writer.orphans.lock().unwrap().contains(&id), "{report:?}");
        } else {
            assert!(
                writer.documents.lock().unwrap().contains_key(&id),
                "{report:?}"
            );
        }
        assert!(
            report
                .failures
                .iter()
                .any(|failure| failure.title == "Launch plan"),
            "{report:?}"
        );
    }
}

/// Live copies of `name`: ready documents, plus pending ones and orphaned
/// content an attempt left (none of which may be lost before a replacement).
fn copies(writer: &Macro, name: &str) -> (usize, usize) {
    let documents = writer.documents.lock().unwrap();
    let ready = documents
        .values()
        .filter(|made| made.name == name && made.ready)
        .count();
    let left = documents
        .values()
        .filter(|made| made.name == name && !made.ready)
        .count()
        + writer.orphans.lock().unwrap().len();
    (ready, left)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_replacement_never_costs_the_old_copy_and_a_retry_leaves_one(pool: PgPool) {
    for case in ["upload", "orphan", "settle"] {
        let owner = teammate(&pool, &format!("drive-replace-{case}"), Uuid::now_v7()).await;
        let reader = Arc::new(reader());
        let writer = Arc::new(Macro::default());
        let shutdown = CancellationToken::new();
        *writer.stop_before_store.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
        write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
        let old = writer
            .documents
            .lock()
            .unwrap()
            .iter()
            .find(|(_, made)| made.name == "Launch plan")
            .map(|(id, _)| *id)
            .unwrap();
        if case == "orphan" {
            // The creator removed its row and left the stored content (409).
            writer.orphan(old).await;
        }
        // The replacement fails after Drive gave the content.
        if case == "settle" {
            for statement in [
                "CREATE SEQUENCE drive_replace_settle_failures",
                r#"CREATE FUNCTION drive_fail_replace_settling_once() RETURNS trigger AS $$
                   BEGIN
                     IF NEW.status = 'imported' AND OLD.status = 'importing'
                        AND NEW.foreign_id = '1DocPlan00000000001'
                        AND nextval('drive_replace_settle_failures') = 1 THEN
                       RAISE EXCEPTION 'the ledger is unavailable';
                     END IF;
                     RETURN NEW;
                   END $$ LANGUAGE plpgsql"#,
                "CREATE TRIGGER drive_fail_replace_settling_once BEFORE UPDATE ON import_entity FOR EACH ROW EXECUTE FUNCTION drive_fail_replace_settling_once()",
            ] {
                sqlx::raw_sql(statement).execute(&pool).await.unwrap();
            }
        } else {
            writer
                .failing_creates
                .lock()
                .unwrap()
                .insert("Launch plan".to_owned());
        }

        let failed = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

        assert!(
            failed
                .failures
                .iter()
                .any(|failure| failure.title == "Launch plan"),
            "{case}: {failed:?}"
        );
        // What the earlier attempt left is still there.
        if case == "orphan" {
            assert!(writer.orphans.lock().unwrap().contains(&old), "{case}");
        } else {
            assert!(
                writer.documents.lock().unwrap().contains_key(&old),
                "{case}"
            );
        }

        let retried = import(&pool, reader.clone(), writer.clone(), &owner).await;

        assert!(
            !retried
                .failures
                .iter()
                .any(|failure| failure.title == "Launch plan"),
            "{case}: {retried:?}"
        );
        assert_eq!(
            copies(&writer, "Launch plan"),
            (1, 0),
            "{case}: exactly one live copy"
        );
        assert!(
            !writer.documents.lock().unwrap().contains_key(&old),
            "{case}"
        );
    }
}
