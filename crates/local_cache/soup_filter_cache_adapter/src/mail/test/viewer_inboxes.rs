//! The viewer's inboxes as Quick Access reads them before the links read
//! answers: `GraphqlUser:<viewer>` through its fragment, the record whose
//! `emailLinks` the web's `MailAccounts` read writes and Mail's owned scope
//! reads.

use cache_core::record_selection::RecordSelection;

use super::*;

/// The `MailAccounts` document the web writes with, and the record selection
/// Quick Access reads with. Its web test checks both against the generated
/// documents, so a change on either side that the other lacks fails one.
const WEB_DOCUMENTS: &str = include_str!("../../../fixtures/web-viewer-inboxes.json");

fn web_documents() -> Value {
    serde_json::from_str(WEB_DOCUMENTS).unwrap()
}

/// A `MailAccounts` answer listing these inboxes.
fn mail_accounts(links: &[u128]) -> Value {
    let links: Vec<Value> = links
        .iter()
        .map(|&n| {
            json!({
                "id": id(n),
                "macroId": VIEWER,
                "provider": "GMAIL",
                "emailAddress": format!("inbox{n}@example.com"),
                "photoUrl": null,
                "isPrimary": n == 1000,
                "needsReauth": false,
                "draftIsSignal": true,
                "senderName": null,
                "settings": {"signature": null, "signatureOnRepliesForwards": false},
                "sendAs": [],
            })
        })
        .collect();
    json!({"user": {"id": VIEWER, "emailLinks": links}})
}

/// The inbox ids the record read answers for `user`, as Quick Access lists
/// them, or `None` when the cache holds no complete record for them.
async fn viewer_inboxes<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    user: &str,
) -> Option<Vec<String>> {
    let documents = web_documents();
    let selection = RecordSelection::parse(
        engine.schema(),
        documents["viewerInboxes"]["document"].as_str().unwrap(),
        documents["viewerInboxes"]["fragmentName"].as_str().unwrap(),
    )
    .unwrap();
    let mut records = engine
        .read_records_by_keys(
            &selection,
            &[EntityKey(format!("GraphqlUser:{user}").into())],
        )
        .await
        .unwrap()
        .value;
    assert!(records.len() <= 1, "one record per key");
    let record = records.pop()?.record;
    assert_eq!(record["id"], json!(user));
    Some(
        record["emailLinks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|link| link["id"].as_str().unwrap().to_owned())
            .collect(),
    )
}

async fn write_mail_accounts<S: PredicateIndexStorage>(engine: &mut Engine<S>, links: &[u128]) {
    let documents = web_documents();
    write(
        engine,
        documents["mailAccounts"]["document"].as_str().unwrap(),
        &mail_accounts(links),
    )
    .await;
}

async fn answers_the_inbox_read<S: PredicateIndexStorage>(storage: S) {
    let mut engine = Engine::new(storage);
    assert_eq!(
        viewer_inboxes(&mut engine, VIEWER).await,
        None,
        "nothing cached"
    );

    write_mail_accounts(&mut engine, &[1000, 1001]).await;
    assert_eq!(
        viewer_inboxes(&mut engine, VIEWER).await,
        Some(vec![id(1000), id(1001)])
    );
    assert_eq!(
        viewer_inboxes(&mut engine, "macro|other@example.com").await,
        None,
        "another account has no record"
    );

    // A later answer replaces the list: a removed inbox is no longer the
    // viewer's.
    write_mail_accounts(&mut engine, &[1001]).await;
    assert_eq!(
        viewer_inboxes(&mut engine, VIEWER).await,
        Some(vec![id(1001)])
    );
    write_mail_accounts(&mut engine, &[]).await;
    assert_eq!(viewer_inboxes(&mut engine, VIEWER).await, Some(vec![]));
}

#[test]
fn the_fixture_names_the_web_documents() {
    let documents = web_documents();
    assert_eq!(documents["mailAccounts"]["operationName"], "MailAccounts");
    assert_eq!(
        documents["viewerInboxes"]["fragmentName"],
        "QuickAccessViewerInboxesFields"
    );
}

#[test]
fn memory_mail_accounts_answers_the_inbox_read() {
    pollster::block_on(answers_the_inbox_read(InMemoryStorage::new()))
}

#[test]
fn turso_mail_accounts_answers_the_inbox_read() {
    pollster::block_on(answers_the_inbox_read(
        cache_turso::TursoStorage::open_in_memory("mail-viewer-inboxes").unwrap(),
    ))
}
