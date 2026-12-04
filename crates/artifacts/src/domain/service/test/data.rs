//! The artifact's own database: chosen once, written at "Can use".

use models_databases::{DatabaseOp, RowsChange};

use super::*;

fn with_database(declared: DatabaseDeclaration, text: &str) -> PageInput {
    let mut input = page(&[("index.html", text)]);
    input.declares.database = Some(declared);
    input
}

fn ben() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ben@example.com".to_owned()).unwrap()
}

fn can_use(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<CommentAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

fn delete_one_row() -> OpBatch {
    OpBatch::from(vec![DatabaseOp::Rows {
        table: uuid::Uuid::now_v7().into(),
        change: RowsChange::Delete {
            rows: vec![uuid::Uuid::now_v7().into()],
        },
    }])
}

#[tokio::test]
async fn the_first_version_to_declare_a_database_creates_one_its_owner_owns() {
    let service = service_with(true);
    created(&service).await;

    let second = service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Own(true), "<p>two</p>"),
            now(),
        )
        .await
        .unwrap();
    let created = service.databases.created.lock().unwrap().clone();
    assert_eq!(created.len(), 1);
    let database_id = created[0];
    assert_eq!(
        second.declares.database,
        Some(DatabaseDeclaration::Id(database_id))
    );
    assert_eq!(
        service.databases.owners.lock().unwrap()[&database_id],
        ava().as_ref()
    );
    assert_eq!(
        service.artifact(&view()).await.unwrap().database_id,
        Some(database_id)
    );

    // Later versions keep it, whether they say `true` or its id.
    let third = service
        .publish(
            &edit(),
            2,
            with_database(DatabaseDeclaration::Own(true), "<p>three</p>"),
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        third.declares.database,
        Some(DatabaseDeclaration::Id(database_id))
    );
    service
        .publish(
            &edit(),
            3,
            with_database(DatabaseDeclaration::Id(database_id), "<p>four</p>"),
            now(),
        )
        .await
        .unwrap();
    assert_eq!(service.databases.created.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_database_is_fixed_once_chosen() {
    let service = service_with(true);
    created(&service).await;
    service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Own(true), "<p>two</p>"),
            now(),
        )
        .await
        .unwrap();

    let elsewhere = uuid::Uuid::now_v7();
    service
        .databases
        .owners
        .lock()
        .unwrap()
        .insert(elsewhere, ava().as_ref().to_owned());
    let result = service
        .publish(
            &edit(),
            2,
            with_database(DatabaseDeclaration::Id(elsewhere), "<p>three</p>"),
            now(),
        )
        .await;
    assert!(matches!(result, Err(ArtifactError::InvalidPage(_))));
}

#[tokio::test]
async fn a_version_names_only_a_database_its_owner_owns() {
    let service = service_with(true);
    created(&service).await;
    let bens = uuid::Uuid::now_v7();
    let avas = uuid::Uuid::now_v7();
    {
        let mut owners = service.databases.owners.lock().unwrap();
        owners.insert(bens, ben().as_ref().to_owned());
        owners.insert(avas, ava().as_ref().to_owned());
    }

    for refused in [bens, uuid::Uuid::now_v7()] {
        let result = service
            .publish(
                &edit(),
                1,
                with_database(DatabaseDeclaration::Id(refused), "<p>two</p>"),
                now(),
            )
            .await;
        assert!(matches!(result, Err(ArtifactError::InvalidPage(_))));
    }
    assert_eq!(service.artifact(&view()).await.unwrap().database_id, None);

    service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Id(avas), "<p>two</p>"),
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        service.artifact(&view()).await.unwrap().database_id,
        Some(avas)
    );
    assert!(service.databases.created.lock().unwrap().is_empty());
}

/// Attaching a database shares it with everyone who can open the artifact,
/// so an editor cannot attach even one the owner owns.
#[tokio::test]
async fn only_the_owner_attaches_an_existing_database() {
    let service = service_with(true);
    created(&service).await;
    let avas = uuid::Uuid::now_v7();
    service
        .databases
        .owners
        .lock()
        .unwrap()
        .insert(avas, ava().as_ref().to_owned());
    let editor = EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_authenticated_user(
        ben(),
        DOCUMENT,
        EntityType::Document,
    );

    let result = service
        .publish(
            &editor,
            1,
            with_database(DatabaseDeclaration::Id(avas), "<p>two</p>"),
            now(),
        )
        .await;
    assert!(matches!(result, Err(ArtifactError::InvalidPage(_))));
    assert_eq!(service.artifact(&view()).await.unwrap().database_id, None);
}

#[tokio::test]
async fn a_database_another_artifact_keeps_is_refused() {
    let service = service_with(true);
    created(&service).await;
    let kept = uuid::Uuid::now_v7();
    service
        .databases
        .owners
        .lock()
        .unwrap()
        .insert(kept, ava().as_ref().to_owned());
    service
        .records
        .databases
        .lock()
        .unwrap()
        .insert("other-artifact".to_owned(), Some(kept));

    let result = service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Id(kept), "<p>two</p>"),
            now(),
        )
        .await;
    assert!(matches!(result, Err(ArtifactError::InvalidPage(_))));
}

#[tokio::test]
async fn creating_records_the_artifact_and_its_database() {
    let service = service_with(true);
    let artifact = service
        .create(
            &CreationPrincipal::User(ava()),
            CreateArtifact {
                name: "Pipeline".to_owned(),
                project_id: None,
                page: with_database(DatabaseDeclaration::Own(true), "<p>one</p>"),
                origin_session: None,
            },
            now(),
        )
        .await
        .unwrap();

    let database_id = service.databases.created.lock().unwrap()[0];
    assert_eq!(artifact.database_id, Some(database_id));
    assert_eq!(
        service.records.databases.lock().unwrap()[DOCUMENT],
        Some(database_id)
    );

    let plain = service_with(true);
    created(&plain).await;
    assert_eq!(plain.records.databases.lock().unwrap()[DOCUMENT], None);
}

#[tokio::test]
async fn restoring_keeps_the_database_the_artifact_keeps() {
    let service = service_with(true);
    created(&service).await;
    service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Own(true), "<p>two</p>"),
            now(),
        )
        .await
        .unwrap();
    let database_id = service.databases.created.lock().unwrap()[0];

    // Version 1 declared none: its structure is not the page's, so the
    // database stays.
    let restored = service.restore(&edit(), 1, 2, None, now()).await.unwrap();
    assert_eq!(restored.declares.database, None);
    let restored = service.restore(&edit(), 2, 3, None, now()).await.unwrap();
    assert_eq!(
        restored.declares.database,
        Some(DatabaseDeclaration::Id(database_id))
    );
    assert_eq!(service.databases.created.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn anyone_who_can_use_the_artifact_writes_rows_as_themselves() {
    let service = service_with(true);
    created(&service).await;
    assert!(matches!(
        service
            .apply_database_rows(&can_use(ben()), delete_one_row())
            .await,
        Err(ArtifactError::NoDatabase)
    ));

    service
        .publish(
            &edit(),
            1,
            with_database(DatabaseDeclaration::Own(true), "<p>two</p>"),
            now(),
        )
        .await
        .unwrap();
    let database_id = service.databases.created.lock().unwrap()[0];
    service
        .apply_database_rows(&can_use(ben()), delete_one_row())
        .await
        .unwrap();
    assert_eq!(
        *service.databases.writes.lock().unwrap(),
        vec![(database_id, ben().as_ref().to_owned(), 1)]
    );

    // Access through the artifact ends in the trash; the database stays.
    service
        .documents
        .trashed
        .lock()
        .unwrap()
        .push(DOCUMENT.to_owned());
    assert!(matches!(
        service
            .apply_database_rows(&can_use(ben()), delete_one_row())
            .await,
        Err(ArtifactError::NotFound)
    ));
    assert_eq!(service.databases.writes.lock().unwrap().len(), 1);
    assert!(service.databases.discarded.lock().unwrap().is_empty());
}
