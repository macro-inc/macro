//! Folder order across plans and failures.

use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_left_out_earlier_is_written_before_a_new_subfolder_in_it(pool: PgPool) {
    let owner = teammate(&pool, "drive-replan-order", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    // The first review leaves Projects out; what is in it goes to the top.
    import_leaving_out(
        &pool,
        Arc::new(reader()),
        writer.clone(),
        &owner,
        &["1FolderProjects0001"],
    )
    .await
    .1
    .unwrap();
    assert_eq!(writer.folder("2025").parent, None);
    assert!(
        writer
            .folders
            .lock()
            .unwrap()
            .iter()
            .all(|f| f.name != "Projects")
    );

    // Drive gains a subfolder of Projects; the next review keeps Projects.
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1FolderQ3000000001",
        "Q3",
        ItemKind::Folder,
        "application/vnd.google-apps.folder",
        Some("1FolderProjects0001"),
    ));
    grown.inventory.items.push(item(
        "1DocQ3Plan00000001",
        "Q3 plan",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderQ3000000001"),
    ));
    grown.exports.insert(
        ("1DocQ3Plan00000001".to_owned(), ExportFormat::Markdown),
        b"# Q3 plan\n".to_vec(),
    );
    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let projects = writer.folder("Projects");
    let q3 = writer.folder("Q3");
    assert_eq!(q3.parent, Some(projects.id));
    assert_eq!(writer.made("Q3 plan").folder, Some(q3.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn items_in_a_folder_that_failed_wait_for_the_next_run(pool: PgPool) {
    let owner = teammate(&pool, "drive-parent-failed", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    writer
        .failing_folders
        .lock()
        .unwrap()
        .insert("Projects".to_owned());

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;

    // Projects failed; nothing in it was filed at the top in its place.
    assert!(
        writer
            .folders
            .lock()
            .unwrap()
            .iter()
            .all(|f| f.name != "Projects")
    );
    assert!(writer.documents.lock().unwrap().is_empty(), "{report:?}");
    let failed: Vec<&str> = report.failures.iter().map(|f| f.title.as_str()).collect();
    assert!(failed.contains(&"Projects"), "{report:?}");
    assert!(failed.contains(&"Launch plan"), "{report:?}");

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{report:?}");
    let projects = writer.folder("Projects");
    assert_eq!(writer.made("Launch plan").folder, Some(projects.id));
}
