//! Connection, rollout and grant loss: when Drive is not read.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_a_connection_the_user_is_asked_to_connect_and_no_import_fails(pool: PgPool) {
    let owner = teammate(&pool, "drive-unconnected", Uuid::now_v7()).await;
    let mut reader = reader();
    reader.connected = false;
    let service = drive_service(
        &pool,
        Arc::new(reader),
        Arc::new(Macro::default()),
        TaskTracker::new(),
    );

    let result = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;

    assert!(
        matches!(result, Err(ImportError::Drive(DriveError::NotConnected))),
        "{result:?}"
    );
    let report = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_the_rollout_flag_nothing_is_planned_or_read(pool: PgPool) {
    let owner = teammate(&pool, "drive-flag-off", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    // A host without a flag client: the Drive import is off.
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_drive(reader.clone(), Arc::new(Macro::default()));

    let result = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;

    assert!(
        matches!(
            result,
            Err(ImportError::NotRolledOut(ImportSource::GoogleDrive))
        ),
        "{result:?}"
    );
    assert_eq!(*reader.listings.lock().unwrap(), 0);
    let report = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_approved_after_the_flag_went_off_reads_nothing_from_drive(pool: PgPool) {
    let owner = teammate(&pool, "drive-flag-turned-off", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let rollout = Rollout::on();
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_drive(reader.clone(), {
        writer.attach(&pool);
        writer.clone()
    })
    .with_import_rollout(rollout.clone());
    let planned = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(&pool, &service, &owner).await;

    rollout.turn_off();
    let started = service
        .start_workspace_write(
            &owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await;
    tracker.close();
    tracker.wait().await;

    assert!(
        matches!(
            started,
            Err(ImportError::NotRolledOut(ImportSource::GoogleDrive))
        ),
        "{started:?}"
    );
    assert!(reader.fetched.lock().unwrap().is_empty());
    assert!(writer.documents.lock().unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_grant_lost_during_the_write_stops_it_and_asks_to_reconnect(pool: PgPool) {
    let owner = teammate(&pool, "drive-grant-lost", Uuid::now_v7()).await;
    let mut reader = reader();
    // The Doc is exported, then the grant stops working.
    reader.lost_after = Some(1);
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let (report, started) =
        import_leaving_out(&pool, reader.clone(), writer.clone(), &owner, &[]).await;

    started.unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::AccessLost),
        "{report:?}"
    );
    // What was written stays; nothing after the loss was read.
    assert!(!writer.made("Launch plan").body.is_empty());
    assert_eq!(reader.fetched.lock().unwrap().len(), 1);
    assert_eq!(writer.documents.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_grant_lost_before_an_adopted_write_resumes_stops_it_and_asks_to_reconnect(pool: PgPool) {
    let owner = teammate(&pool, "drive-grant-lost-adopt", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, Arc::new(reader()), writer.clone(), &owner, shutdown).await;
    let mut lost = reader();
    lost.lost_after = Some(0);

    let report = adopt(&pool, Arc::new(lost), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::AccessLost),
        "{report:?}"
    );
    assert!(writer.made("Launch plan").ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connection_removed_during_the_write_stops_it_and_asks_to_reconnect(pool: PgPool) {
    let owner = teammate(&pool, "drive-connection-removed", Uuid::now_v7()).await;
    let mut reader = reader();
    // The Doc is exported, then the connection is gone (no handle, or one
    // that needs reauthorization).
    reader.lost_after = Some(1);
    reader.lost_with = || DriveError::NotConnected;
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let (report, started) =
        import_leaving_out(&pool, reader.clone(), writer.clone(), &owner, &[]).await;

    started.unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::AccessLost),
        "{report:?}"
    );
    assert!(!writer.made("Launch plan").body.is_empty());
    assert_eq!(reader.fetched.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connection_removed_before_an_adopted_write_resumes_asks_to_reconnect(pool: PgPool) {
    let owner = teammate(&pool, "drive-connection-removed-adopt", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, Arc::new(reader()), writer.clone(), &owner, shutdown).await;
    let mut gone = reader();
    gone.lost_after = Some(0);
    gone.lost_with = || DriveError::NotConnected;

    let report = adopt(&pool, Arc::new(gone), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::AccessLost),
        "{report:?}"
    );
    assert!(writer.made("Launch plan").ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_lost_grant_stays_the_runs_reason_when_its_row_cannot_be_marked(pool: PgPool) {
    let owner = teammate(&pool, "drive-grant-lost-mark", Uuid::now_v7()).await;
    // Marking a row failed (back to staged with a reason) errors.
    for statement in [
        r#"CREATE FUNCTION drive_fail_marking_failed() RETURNS trigger AS $$
           BEGIN
             IF NEW.status = 'staged' AND OLD.status = 'importing'
                AND NEW.last_error IS NOT NULL THEN
               RAISE EXCEPTION 'the ledger is unavailable';
             END IF;
             RETURN NEW;
           END $$ LANGUAGE plpgsql"#,
        "CREATE TRIGGER drive_fail_marking_failed BEFORE UPDATE ON import_entity FOR EACH ROW EXECUTE FUNCTION drive_fail_marking_failed()",
    ] {
        sqlx::raw_sql(statement).execute(&pool).await.unwrap();
    }
    let mut reader = reader();
    reader.lost_after = Some(1);
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let (report, started) =
        import_leaving_out(&pool, reader.clone(), writer.clone(), &owner, &[]).await;

    started.unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::AccessLost),
        "{report:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_stopped_by_the_daily_project_quota_says_so(pool: PgPool) {
    let owner = teammate(&pool, "drive-project-quota", Uuid::now_v7()).await;
    let mut reader = reader();
    reader.listing_error = Some(|| DriveError::ProjectQuota);
    let service = drive_service(
        &pool,
        Arc::new(reader),
        Arc::new(Macro::default()),
        TaskTracker::new(),
    );

    let _ = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;
    let report = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();

    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::ProjectQuota),
        "{report:?}"
    );
    // The kind survives the stored run, not only the live answer.
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT error_kind FROM import_run WHERE user_id = $1 AND source = 'google_drive'",
    )
    .bind(owner.as_ref())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.as_deref(), Some("project_quota"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn with_the_flag_off_a_plan_still_reports_and_cancels_but_reads_as_unavailable(pool: PgPool) {
    let owner = teammate(&pool, "drive-flag-off-status", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let rollout = Rollout::on();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_drive(reader.clone(), Arc::new(Macro::default()))
    .with_import_rollout(rollout.clone());
    let planned = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    assert!(
        service
            .workspace_import_rolled_out(&owner, ImportSource::GoogleDrive)
            .await
    );
    let listed = *reader.listings.lock().unwrap();

    rollout.turn_off();

    assert!(
        !service
            .workspace_import_rolled_out(&owner, ImportSource::GoogleDrive)
            .await
    );
    let status = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(status.status, Some(RunStatus::Ready), "{status:?}");
    service
        .cancel_workspace_import(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    // Cancel only ever reduces work: a plan waiting for approval stays
    // readable, as it would with the flag on.
    let after = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(after.status, Some(RunStatus::Ready), "{after:?}");
    // Neither read Drive.
    assert_eq!(*reader.listings.lock().unwrap(), listed);
    assert!(reader.fetched.lock().unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_daily_quota_running_out_mid_write_stops_it_as_project_quota(pool: PgPool) {
    let owner = teammate(&pool, "drive-quota-mid-write", Uuid::now_v7()).await;
    let mut reader = reader();
    // The Doc is exported, then Macro's daily quota is gone.
    reader.lost_after = Some(1);
    reader.lost_with = || DriveError::ProjectQuota;
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let (report, started) =
        import_leaving_out(&pool, reader.clone(), writer.clone(), &owner, &[]).await;

    started.unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::ProjectQuota),
        "{report:?}"
    );
    // What was written stays; nothing after the quota ran out was read.
    assert!(!writer.made("Launch plan").body.is_empty());
    assert_eq!(reader.fetched.lock().unwrap().len(), 1);
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT error_kind FROM import_run WHERE user_id = $1 AND source = 'google_drive'",
    )
    .bind(owner.as_ref())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.as_deref(), Some("project_quota"));
}
