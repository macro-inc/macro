//! Remix: a new artifact for whoever remixes, from the current version.

use super::*;
use crate::domain::models::{RemixArtifact, SharedReadDeclaration};

fn ben() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ben@example.com".to_owned()).unwrap()
}

/// Ben's View receipt on the original.
fn ben_views() -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        ben(),
        DOCUMENT,
        EntityType::Document,
    )
}

/// The original is shared with Ben himself, not only by its link.
fn shared_with_ben(service: &Service) {
    service
        .documents
        .granted
        .lock()
        .unwrap()
        .push(ben().as_ref().to_owned());
}

fn remix_request() -> RemixArtifact {
    RemixArtifact {
        name: None,
        origin_session: None,
    }
}

#[tokio::test]
async fn a_remix_copies_the_current_version_for_whoever_remixes_it() {
    let service = service_with(true);
    created(&service).await;
    let mut second = page(&[("index.html", "<p>two</p>"), ("app.js", "go()")]);
    second.declares.shared.insert(
        "quotas".to_owned(),
        SharedReadDeclaration {
            saved_query: uuid::Uuid::now_v7(),
        },
    );
    let original = service.publish(&edit(), 1, second, now()).await.unwrap();

    let remix = service
        .remix(
            &ben_views(),
            &CreationPrincipal::BotForUser {
                bot: BotId::TEST_A,
                user: ben(),
            },
            remix_request(),
            now(),
        )
        .await
        .unwrap();

    assert_eq!(remix.document_id, REMIX);
    assert_eq!(remix.name, "Pipeline remix");
    assert_eq!(
        remix.remixed_from,
        Some(RemixOrigin {
            document_id: Some(DOCUMENT.to_owned()),
            version: 2,
        })
    );
    assert_eq!(remix.current.number, 1);
    assert_eq!(remix.current.files, original.files);
    assert_eq!(remix.current.declares, original.declares);
    assert_eq!(remix.current.publisher.user_id, ben());
    assert_eq!(remix.current.publisher.bot_id, Some(BotId::TEST_A));
    assert_eq!(
        remix.current.message.as_deref(),
        Some("Remixed from Pipeline version 2")
    );
    // The bytes are the remix's own, so it serves without the original.
    for file in remix.current.files.values() {
        assert!(service.objects.get(REMIX, &file.sha256).await.is_ok());
    }
    assert_eq!(
        service.documents.get(REMIX).await.unwrap().unwrap().owner,
        Some(ben())
    );
}

#[tokio::test]
async fn a_remix_gets_an_empty_copy_of_the_database_the_original_keeps() {
    let service = service_with(true);
    created(&service).await;
    shared_with_ben(&service);
    let mut second = page(&[("index.html", "<p>two</p>")]);
    second.declares.database = Some(DatabaseDeclaration::Own(true));
    service.publish(&edit(), 1, second, now()).await.unwrap();
    let kept = service.records.database(DOCUMENT).await.unwrap().unwrap();

    let remix = service
        .remix(
            &ben_views(),
            &CreationPrincipal::User(ben()),
            remix_request(),
            now(),
        )
        .await
        .unwrap();

    let duplicated = service.databases.duplicated.lock().unwrap().clone();
    assert_eq!(duplicated.len(), 1);
    let (source, copy) = duplicated[0];
    assert_eq!(source, kept);
    assert_eq!(remix.database_id, Some(copy));
    assert_eq!(
        remix.current.declares.database,
        Some(DatabaseDeclaration::Id(copy))
    );
    assert_eq!(
        service.databases.owners.lock().unwrap()[&copy],
        ben().as_ref()
    );
    assert_eq!(
        service.records.database(DOCUMENT).await.unwrap(),
        Some(kept),
        "the original keeps its own"
    );
}

#[tokio::test]
async fn a_remix_shares_its_own_rows_where_the_original_shared_its_database() {
    let service = service_with(true);
    created(&service).await;
    shared_with_ben(&service);
    let (quotas, deals) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
    let mut second = page(&[("index.html", "<p>two</p>")]);
    second.declares.database = Some(DatabaseDeclaration::Own(true));
    second.declares.shared.insert(
        "quotas".to_owned(),
        SharedReadDeclaration {
            saved_query: quotas,
        },
    );
    second.declares.shared.insert(
        "deals".to_owned(),
        SharedReadDeclaration { saved_query: deals },
    );
    service.publish(&edit(), 1, second, now()).await.unwrap();
    let kept = service.records.database(DOCUMENT).await.unwrap().unwrap();
    // Quotas reads the original's own database; deals reads another one.
    service
        .databases
        .queries
        .lock()
        .unwrap()
        .extend([(quotas, kept), (deals, uuid::Uuid::now_v7())]);

    let remix = service
        .remix(
            &ben_views(),
            &CreationPrincipal::User(ben()),
            remix_request(),
            now(),
        )
        .await
        .unwrap();

    let copy = remix.database_id.unwrap();
    let shared = &remix.current.declares.shared;
    let remixed_quotas = shared["quotas"].saved_query;
    assert_ne!(remixed_quotas, quotas);
    assert_eq!(
        service.databases.queries.lock().unwrap()[&remixed_quotas],
        copy,
        "the remix's quotas read its own copy"
    );
    assert_eq!(
        shared["deals"].saved_query, deals,
        "a read of another database waits for that database's owner"
    );
    let original = service.current(DOCUMENT).await.unwrap();
    assert_eq!(original.declares.shared["quotas"].saved_query, quotas);
}

/// Someone here only by the original's link can't read its database
/// through the page, so their remix gets a new database rather than a copy
/// of its structure, and its shared reads keep the original's queries,
/// waiting for that database's owner.
#[tokio::test]
async fn a_remix_by_link_alone_copies_nothing_from_the_database() {
    let service = service_with(true);
    created(&service).await;
    let quotas = uuid::Uuid::now_v7();
    let mut second = page(&[("index.html", "<p>two</p>")]);
    second.declares.database = Some(DatabaseDeclaration::Own(true));
    second.declares.shared.insert(
        "quotas".to_owned(),
        SharedReadDeclaration {
            saved_query: quotas,
        },
    );
    service.publish(&edit(), 1, second, now()).await.unwrap();
    let kept = service.records.database(DOCUMENT).await.unwrap().unwrap();
    service
        .databases
        .queries
        .lock()
        .unwrap()
        .insert(quotas, kept);

    let remix = service
        .remix(
            &ben_views(),
            &CreationPrincipal::User(ben()),
            remix_request(),
            now(),
        )
        .await
        .unwrap();

    assert!(service.databases.duplicated.lock().unwrap().is_empty());
    let copy = remix.database_id.unwrap();
    assert_ne!(copy, kept);
    assert!(service.databases.created.lock().unwrap().contains(&copy));
    assert_eq!(remix.current.declares.shared["quotas"].saved_query, quotas);
    assert_eq!(service.databases.queries.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_remix_that_fails_leaves_no_document_or_database() {
    let service = service_with(true);
    created(&service).await;
    shared_with_ben(&service);
    let mut second = page(&[("index.html", "<p>two</p>")]);
    second.declares.database = Some(DatabaseDeclaration::Own(true));
    let original = service.publish(&edit(), 1, second, now()).await.unwrap();
    // The original's bytes are gone, so copying them fails after the
    // database is made.
    service
        .objects
        .0
        .lock()
        .unwrap()
        .retain(|(document_id, sha256), _| {
            document_id != DOCUMENT || *sha256 != original.files["index.html"].sha256
        });

    let result = service
        .remix(
            &ben_views(),
            &CreationPrincipal::User(ben()),
            remix_request(),
            now(),
        )
        .await;

    assert!(matches!(result, Err(ArtifactError::NotFound)));
    assert_eq!(
        *service.documents.discarded.lock().unwrap(),
        vec![REMIX.to_owned()]
    );
    let duplicated = service.databases.duplicated.lock().unwrap().clone();
    assert_eq!(
        *service.databases.discarded.lock().unwrap(),
        vec![duplicated[0].1]
    );
}

#[tokio::test]
async fn a_trashed_artifact_is_not_remixed() {
    let service = service_with(true);
    created(&service).await;
    service
        .documents
        .trashed
        .lock()
        .unwrap()
        .push(DOCUMENT.to_owned());

    let result = service
        .remix(
            &ben_views(),
            &CreationPrincipal::User(ben()),
            remix_request(),
            now(),
        )
        .await;

    assert!(matches!(result, Err(ArtifactError::NotFound)));
    assert!(
        !service
            .documents
            .documents
            .lock()
            .unwrap()
            .contains_key(REMIX)
    );
}

#[test]
fn a_long_name_is_cut_short_to_fit_its_remix_suffix() {
    let name = super::super::remix::remix_name(&"a".repeat(200));
    assert_eq!(name.chars().count(), 200);
    assert!(name.ends_with(" remix"));
}
