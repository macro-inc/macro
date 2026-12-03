//! Owner-only filing: shared destinations, the filing guard and private folders.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rerun_never_files_new_items_into_a_folder_the_owner_shared(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-rerun", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects");
    writer.shared.lock().unwrap().insert(projects.id);

    let mut grown = reader();
    grown.inventory.items.push(item(
        "1DocNotes000000001",
        "Kickoff notes",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    grown.exports.insert(
        ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
        b"# Kickoff notes\n".to_vec(),
    );
    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let notes = writer.made("Kickoff notes");
    assert_ne!(notes.folder, Some(projects.id));
    assert!(!reachable_by_others(&writer, notes.folder).await);
    // Filed in a private folder of the same name; the shared one is untouched.
    let twin = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .find(|folder| Some(folder.id) == notes.folder)
        .cloned()
        .unwrap();
    assert_eq!(twin.name, "Projects");
    assert_eq!(writer.made("Launch plan").folder, Some(projects.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_write_never_files_into_a_folder_shared_after_it_stopped(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-adopt", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    // The whole import's root folder is shared while no process runs.
    let root = writer.folder("Google Drive");
    writer.shared.lock().unwrap().insert(root.id);

    let report = adopt(&pool, reader, writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    for name in ["Brief.pdf", "Budget"] {
        let made = writer.made(name);
        assert!(made.folder.is_some(), "{name}");
        assert!(!reachable_by_others(&writer, made.folder).await, "{name}");
    }
    // The Doc the stopped write had stored is not published where it was
    // filed: the published copy is in a folder only the owner reaches, and
    // the stored one stays unpublished.
    let plans: Vec<Made> = writer
        .documents
        .lock()
        .unwrap()
        .values()
        .filter(|made| made.name == "Launch plan" && !made.trashed)
        .cloned()
        .collect();
    let published: Vec<&Made> = plans.iter().filter(|made| made.ready).collect();
    assert_eq!(published.len(), 1, "{plans:?}");
    assert!(published[0].folder.is_some());
    assert!(!reachable_by_others(&writer, published[0].folder).await);
    for made in &plans {
        if reachable_by_others(&writer, made.folder).await {
            assert!(!made.ready, "{made:?}");
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_filing_the_guard_refuses_goes_to_a_private_folder_instead(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-race", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    // The owner shares Projects after the import's own check passed, so only
    // the filing guard sees it (the writer answers PrivateFilingRefused, as
    // the real adapter does when refuse_filing refuses under NoSend). The
    // guard itself is the shared one; this proves Drive's handling of it.
    *writer.share_before_filing.lock().unwrap() =
        Some(("Brief.pdf".to_owned(), "Projects".to_owned()));

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let brief = writer.made("Brief.pdf");
    assert_ne!(brief.folder, Some(writer.folder("Projects").id));
    assert!(!writer.reachable(brief.folder.unwrap()));
    // What was filed before the share stays where it was.
    assert_eq!(
        writer.made("Launch plan").folder,
        Some(writer.folder("Projects").id)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_private_folder_is_replaced_once_for_every_new_item(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-deleted", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1DocNotes000000001",
        "Kickoff notes",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    grown.exports.insert(
        ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
        b"# Kickoff notes\n".to_vec(),
    );
    import(&pool, Arc::new(grown), writer.clone(), &owner).await;
    let first_twin = writer.made("Kickoff notes").folder.unwrap();
    // The owner deletes the private folder.
    writer
        .folders
        .lock()
        .unwrap()
        .retain(|folder| folder.id != first_twin);

    let mut more = reader();
    for (file, name) in [
        ("1DocMore0000000001", "Agenda"),
        ("1DocMore0000000002", "Minutes"),
    ] {
        more.inventory.items.push(item(
            file,
            name,
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderProjects0001"),
        ));
        more.exports.insert(
            (file.to_owned(), ExportFormat::Markdown),
            format!("# {name}\n").into_bytes(),
        );
    }
    let report = import(&pool, Arc::new(more), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let agenda = writer.made("Agenda").folder.unwrap();
    assert_eq!(writer.made("Minutes").folder, Some(agenda));
    assert_ne!(agenda, first_twin);
    assert!(!writer.reachable(agenda));
    let twins = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .filter(|folder| folder.name == "Projects" && folder.id != projects)
        .count();
    // The deleted twin and exactly one replacement.
    assert_eq!(twins, 1);

    // A later plan and approval keeps using that replacement.
    let mut later = reader();
    later.inventory.items.push(item(
        "1DocMore0000000003",
        "Retro",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    later.exports.insert(
        ("1DocMore0000000003".to_owned(), ExportFormat::Markdown),
        b"# Retro\n".to_vec(),
    );
    import(&pool, Arc::new(later), writer.clone(), &owner).await;
    assert_eq!(writer.made("Retro").folder, Some(agenda));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_private_folder_the_owner_later_shared_by_link_is_replaced(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-linked", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1DocNotes000000001",
        "Kickoff notes",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    grown.exports.insert(
        ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
        b"# Kickoff notes\n".to_vec(),
    );
    import(&pool, Arc::new(grown), writer.clone(), &owner).await;
    let first_twin = writer.made("Kickoff notes").folder.unwrap();
    // Between runs the owner turns the twin's link on: it is shared now.
    writer.shared.lock().unwrap().insert(first_twin);

    let mut later = reader();
    later.inventory.items.push(item(
        "1DocMore0000000003",
        "Retro",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    later.exports.insert(
        ("1DocMore0000000003".to_owned(), ExportFormat::Markdown),
        b"# Retro\n".to_vec(),
    );
    let report = import(&pool, Arc::new(later), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let retro = writer.made("Retro").folder.unwrap();
    assert_ne!(retro, first_twin);
    assert_ne!(retro, projects);
    assert!(!writer.reachable(retro));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_private_folder_shared_during_the_write_is_replaced_for_what_follows(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-shared-mid-write", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    // The next plan adds a Doc to Projects and a folder with a Doc of its own.
    let mut grown = reader();
    grown.inventory.items.extend([
        item(
            "1DocAgenda00000001",
            "Agenda",
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderProjects0001"),
        ),
        item(
            "1FolderNotes000001",
            "Notes",
            ItemKind::Folder,
            "application/vnd.google-apps.folder",
            Some("1FolderProjects0001"),
        ),
        item(
            "1DocKickoff0000001",
            "Kickoff notes",
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderNotes000001"),
        ),
    ]);
    for (file, name) in [
        ("1DocAgenda00000001", "Agenda"),
        ("1DocKickoff0000001", "Kickoff notes"),
    ] {
        grown.exports.insert(
            (file.to_owned(), ExportFormat::Markdown),
            format!("# {name}\n").into_bytes(),
        );
    }
    // Notes is made in Projects' private folder; once Agenda is filed there,
    // the owner shares that private folder too.
    *writer.share_after_filing.lock().unwrap() = Some("Agenda".to_owned());

    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let first_twin = writer.made("Agenda").folder.unwrap();
    assert_ne!(first_twin, projects);
    let kickoff = writer.made("Kickoff notes").folder;
    assert!(kickoff.is_some());
    assert!(!reachable_by_others(&writer, kickoff).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_private_folder_shared_while_another_is_made_in_it_is_replaced(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-shared-at-filing", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    // The next plan adds a folder to Projects with two Docs in it.
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1FolderNotes000001",
        "Notes",
        ItemKind::Folder,
        "application/vnd.google-apps.folder",
        Some("1FolderProjects0001"),
    ));
    for (file, name) in [
        ("1DocAgenda00000001", "Agenda"),
        ("1DocKickoff0000001", "Kickoff notes"),
    ] {
        grown.inventory.items.push(item(
            file,
            name,
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderNotes000001"),
        ));
        grown.exports.insert(
            (file.to_owned(), ExportFormat::Markdown),
            format!("# {name}\n").into_bytes(),
        );
    }
    // Notes is made in Projects' private folder. Once Agenda is filed in
    // Notes, the owner shares Notes, so Kickoff notes needs a private Notes;
    // and while that one is being made in Projects' private folder (after the
    // import checked it), the owner shares that folder too.
    *writer.share_after_filing.lock().unwrap() = Some("Agenda".to_owned());
    *writer.share_destination_at_filing.lock().unwrap() = Some(("Notes".to_owned(), 2));

    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let kickoff = writer.made("Kickoff notes").folder;
    assert!(kickoff.is_some());
    assert!(!reachable_by_others(&writer, kickoff).await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_private_folder_deleted_during_the_write_is_replaced_for_what_follows(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-deleted-mid-write", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    let mut grown = reader();
    for (file, name) in [
        ("1DocAgenda00000001", "Agenda"),
        ("1DocMinutes0000001", "Minutes"),
    ] {
        grown.inventory.items.push(item(
            file,
            name,
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderProjects0001"),
        ));
        grown.exports.insert(
            (file.to_owned(), ExportFormat::Markdown),
            format!("# {name}\n").into_bytes(),
        );
    }
    // Once Agenda is filed in Projects' private folder, the owner deletes
    // that folder.
    *writer.delete_after_filing.lock().unwrap() = Some("Agenda".to_owned());

    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let deleted = writer.made("Agenda").folder.unwrap();
    let minutes = writer.made("Minutes").folder.unwrap();
    assert_ne!(minutes, deleted);
    assert_ne!(minutes, projects);
    assert!(!reachable_by_others(&writer, Some(minutes)).await);
}
