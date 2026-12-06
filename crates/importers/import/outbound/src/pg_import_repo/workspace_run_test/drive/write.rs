//! What a write makes: folders, documents and files, losses, names and totals.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn writes_my_drive_into_folders_documents_and_files_and_reruns_add_nothing(pool: PgPool) {
    let owner = teammate(&pool, "drive-owner", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    // The tree, under one folder for My Drive.
    let root = writer.folder("Google Drive");
    assert_eq!(root.parent, None);
    let projects = writer.folder("Projects");
    assert_eq!(projects.parent, Some(root.id));
    assert_eq!(writer.folder("2025").parent, Some(projects.id));
    assert_eq!(writer.folders.lock().unwrap().len(), 3);

    // A Doc becomes markdown without its embedded image, in its folder, with
    // Drive's dates.
    let plan = writer.made("Launch plan");
    assert_eq!(plan.file_type, "md");
    assert_eq!(
        String::from_utf8(plan.body).unwrap(),
        "# Launch plan\n\nShip it.\n\n\n\n"
    );
    assert_eq!(plan.folder, Some(projects.id));
    let dates = plan.dates.unwrap();
    assert_eq!(dates.created.to_rfc3339(), "2026-01-02T10:00:00+00:00");
    assert_eq!(dates.last_edited.to_rfc3339(), "2026-03-04T10:00:00+00:00");

    // An upload keeps its bytes; a Sheet is exported to a workbook.
    let brief = writer.made("Brief.pdf");
    assert_eq!(brief.file_type, "pdf");
    assert_eq!(brief.body, b"%PDF\xff\x00");
    assert_eq!(brief.folder, Some(projects.id));
    let budget = writer.made("Budget");
    assert_eq!(budget.file_type, "xlsx");
    assert_eq!(budget.body, b"PK\x03\x04sheet");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);

    // Everything goes to the user's own Macro.
    assert!(
        writer
            .visibilities
            .lock()
            .unwrap()
            .iter()
            .all(|visibility| *visibility == ImportVisibility::Personal)
    );
    // Skipped items are never fetched.
    let fetched = reader.fetched.lock().unwrap().clone();
    assert!(!fetched.iter().any(|file| file == "1VideoLarge000001"));
    assert!(!fetched.iter().any(|file| file == "1OddFile000000001"));

    let drive = report.drive.unwrap();
    assert_eq!((drive.folders, drive.documents, drive.files), (3, 1, 2));
    assert_eq!(drive.bytes, 6);
    assert_eq!(drive.outside_my_drive, 2);
    assert_eq!(drive.file_limit, 50 * 1024 * 1024);
    assert_eq!(
        drive.losses,
        [
            DriveLossCount {
                loss: DriveLoss::TooLarge,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::UnsupportedFileType,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::UnsupportedGoogleType,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::Shortcut,
                count: 1
            },
        ]
    );

    // A second run of the same Drive completes and makes nothing new.
    let fetched = reader.fetched.lock().unwrap().len();
    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    // Projects, 2025, the Doc, the PDF and the Sheet.
    assert_eq!(report.drive.unwrap().already_imported, 5);
    assert_eq!(reader.fetched.lock().unwrap().len(), fetched);
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_item_is_reported_and_the_next_run_writes_only_it(pool: PgPool) {
    let owner = teammate(&pool, "drive-retry", Uuid::now_v7()).await;
    let reader = reader();
    reader
        .failing
        .lock()
        .unwrap()
        .insert("1PdfBrief0000000001".to_owned());
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(report.failures[0].title, "Brief.pdf");
    assert_eq!(
        report.error.as_deref(),
        Some("1 objects could not be imported. Plan again to retry them.")
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 2);

    let fetched_before = reader.fetched.lock().unwrap().len();
    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    // Only the failed file was fetched again.
    assert_eq!(
        reader.fetched.lock().unwrap()[fetched_before..],
        ["1PdfBrief0000000001".to_owned()]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_google_will_not_export_fails_with_a_reason_the_card_can_show(pool: PgPool) {
    let owner = teammate(&pool, "drive-big-doc", Uuid::now_v7()).await;
    let mut reader = reader();
    reader.too_large.insert("1DocPlan00000000001".to_owned());
    let writer = Arc::new(Macro::default());

    let report = import(&pool, Arc::new(reader), writer.clone(), &owner).await;

    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(
        report.failures[0].reason.as_deref(),
        Some("Google Drive would not export this Doc because it is too large.")
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn what_drive_will_not_let_the_user_download_or_size_is_skipped_with_its_loss(pool: PgPool) {
    let owner = teammate(&pool, "drive-restricted", Uuid::now_v7()).await;
    let mut reader = reader();
    for item in &mut reader.inventory.items {
        match item.name.as_str() {
            // Its owner turned off downloads.
            "Launch plan" => item.can_download = false,
            // Drive lists no size.
            "Brief.pdf" => item.size = None,
            _ => {}
        }
    }
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let losses = report.drive.unwrap().losses;
    assert!(
        losses.contains(&DriveLossCount {
            loss: DriveLoss::Restricted,
            count: 1
        }),
        "{losses:?}"
    );
    assert!(
        losses.contains(&DriveLossCount {
            loss: DriveLoss::UnknownSize,
            count: 1
        }),
        "{losses:?}"
    );
    let fetched = reader.fetched.lock().unwrap().clone();
    assert!(!fetched.contains(&"1DocPlan00000000001".to_owned()));
    assert!(!fetched.contains(&"1PdfBrief0000000001".to_owned()));
    assert_eq!(writer.documents.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_name_longer_than_folders_take_is_cut_and_its_items_follow(pool: PgPool) {
    let owner = teammate(&pool, "drive-long-folder", Uuid::now_v7()).await;
    let long = "Quarterly planning ".repeat(6);
    let mut reader = reader();
    for item in &mut reader.inventory.items {
        if item.name == "Projects" {
            item.name = long.clone();
        }
    }
    let writer = Arc::new(Macro::default());

    let report = import(&pool, Arc::new(reader), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let folder = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .find(|folder| folder.name.starts_with("Quarterly"))
        .cloned()
        .unwrap();
    assert_eq!(folder.name.chars().count(), 100);
    assert_eq!(writer.made("Launch plan").folder, Some(folder.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rerun_with_nothing_new_reports_this_drive_s_totals(pool: PgPool) {
    let owner = teammate(&pool, "drive-nothing-new", Uuid::now_v7()).await;
    // A Drive of one folder holding one Doc: nothing is skipped.
    let only_copies = || {
        let mut reader = reader();
        reader.inventory.items.retain(|item| {
            ["1FolderProjects0001", "1DocPlan00000000001"].contains(&item.id.as_str())
        });
        reader.inventory.outside_my_drive = 2;
        reader
    };
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(only_copies()), writer.clone(), &owner).await;
    let mut grown = only_copies();
    grown.inventory.outside_my_drive = 7;

    let (report, _) = import_leaving_out(&pool, Arc::new(grown), writer.clone(), &owner, &[]).await;

    let drive = report.drive.expect("the plan's totals");
    assert_eq!(drive.already_imported, 2);
    assert_eq!(drive.outside_my_drive, 7);
    assert_eq!(writer.documents.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_item_trashed_in_drive_after_planning_fails_with_that_reason(pool: PgPool) {
    let owner = teammate(&pool, "drive-trashed-later", Uuid::now_v7()).await;
    let reader = reader();
    reader
        .errors
        .lock()
        .unwrap()
        .insert("1PdfBrief0000000001".to_owned(), || DriveError::Trashed);
    let writer = Arc::new(Macro::default());

    let report = import(&pool, Arc::new(reader), writer.clone(), &owner).await;

    let failure = report
        .failures
        .iter()
        .find(|failure| failure.title == "Brief.pdf")
        .expect("the trashed file is a failed row");
    assert_eq!(
        failure.reason.as_deref(),
        Some("It was moved to the trash in Google Drive."),
        "{report:?}"
    );
    assert!(
        !writer
            .documents
            .lock()
            .unwrap()
            .values()
            .any(|made| made.name == "Brief.pdf")
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_replan_of_an_earlier_drive_reports_that_drives_totals(pool: PgPool) {
    let owner = teammate(&pool, "drive-two-drives", Uuid::now_v7()).await;
    // Two Google accounts' Drives, one folder each.
    let account = |root: &str, folder: &str, outside: usize| {
        let mut reader = reader();
        reader.inventory.root = id(root);
        reader.inventory.items = vec![item(
            folder,
            folder,
            ItemKind::Folder,
            "application/vnd.google-apps.folder",
            None,
        )];
        reader.inventory.outside_my_drive = outside;
        reader
    };
    let writer = Arc::new(Macro::default());
    import(
        &pool,
        Arc::new(account("0ARootA00000000", "1FolderA000000001", 3)),
        writer.clone(),
        &owner,
    )
    .await;
    import(
        &pool,
        Arc::new(account("0ARootB00000000", "1FolderB000000001", 9)),
        writer.clone(),
        &owner,
    )
    .await;

    // Account A again: nothing new to stage.
    let (report, _) = import_leaving_out(
        &pool,
        Arc::new(account("0ARootA00000000", "1FolderA000000001", 3)),
        writer.clone(),
        &owner,
        &[],
    )
    .await;

    let drive = report.drive.expect("the plan's totals");
    assert_eq!(drive.outside_my_drive, 3, "{drive:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_plan_shows_no_totals_until_it_has_its_own(pool: PgPool) {
    let owner = teammate(&pool, "drive-totals-run", Uuid::now_v7()).await;
    let account = |root: &str, folder: &str, outside: usize| {
        let mut reader = reader();
        reader.inventory.root = id(root);
        reader.inventory.items = vec![item(
            folder,
            folder,
            ItemKind::Folder,
            "application/vnd.google-apps.folder",
            None,
        )];
        reader.inventory.outside_my_drive = outside;
        reader
    };
    let writer = Arc::new(Macro::default());
    import(
        &pool,
        Arc::new(account("0ARootA00000000", "1FolderA000000001", 3)),
        writer.clone(),
        &owner,
    )
    .await;

    // Account B's plan, still listing.
    let mut listing = account("0ARootB00000000", "1FolderB000000001", 9);
    listing.listing_delay = Some(Duration::from_secs(30));
    let service = drive_service(&pool, Arc::new(listing), writer.clone(), TaskTracker::new());
    let running = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_millis(50),
        )
        .await
        .unwrap();
    assert_eq!(running.status, Some(RunStatus::Running), "{running:?}");
    assert!(
        running
            .drive
            .as_ref()
            .is_none_or(|drive| drive.outside_my_drive == 0 && drive.already_imported == 0),
        "no totals of A while B is planned: {running:?}"
    );

    // Account B's plan, failed before staging anything.
    let mut failing = account("0ARootB00000000", "1FolderB000000001", 9);
    failing.listing_error = Some(|| DriveError::Unavailable);
    let service = drive_service(&pool, Arc::new(failing), writer.clone(), TaskTracker::new());
    // The first plan is still running in its own process: let it be stale.
    sqlx::query(
        "UPDATE import_run SET status = 'failed' WHERE user_id = $1 AND source = 'google_drive'",
    )
    .bind(owner.as_ref())
    .execute(&pool)
    .await
    .unwrap();
    let _ = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;
    let failed = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(failed.status, Some(RunStatus::Failed), "{failed:?}");
    assert!(
        failed
            .drive
            .as_ref()
            .is_none_or(|drive| drive.outside_my_drive == 0 && drive.already_imported == 0),
        "no totals of A for B's failed plan: {failed:?}"
    );
}
