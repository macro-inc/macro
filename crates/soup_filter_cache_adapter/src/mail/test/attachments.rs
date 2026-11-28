use super::*;

const WITH_ATTACHMENTS: &str = r#"query MailAttachments { user { id emailLinks { id } soup(input: {initial:{limit:100,emailView:ALL}}) { items { __typename id cacheProjection ... on GraphqlSoupEmailThread { linkId ownerId inboxVisible isRead isSignal latestInboundMessageTs reminderReturnedAt mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } updatedAt attachments { __typename id mimeType } } } } } }"#;

const ATTACHMENTS_ONLY: &str = r#"query ThreadAttachments { user { id soup(input:{initial:{limit:1}}) { items { __typename id ... on GraphqlSoupEmailThread { attachments { __typename id mimeType } } } } } }"#;

const ATTACHMENT_IDS_ONLY: &str = r#"query ThreadAttachmentIds { user { id soup(input:{initial:{limit:1}}) { items { __typename id ... on GraphqlSoupEmailThread { attachments { __typename id } } } } } }"#;

/// The MIME types of thread `n`'s attachments: a PDF on every fifth thread, a
/// PNG on every seventh, a spreadsheet on every eleventh, and on thread 9 an
/// attachment of no kind and one with no type.
fn mime_types(n: u128) -> Vec<Option<&'static str>> {
    let mut types = Vec::new();
    if n.is_multiple_of(5) {
        types.push(Some("application/pdf"));
    }
    if n.is_multiple_of(7) {
        types.push(Some("image/png"));
    }
    if n.is_multiple_of(11) {
        types.push(Some(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ));
    }
    if n == 9 {
        types.push(Some("application/zip"));
        types.push(None);
    }
    types
}

fn attachment(n: u128, index: u128, mime_type: Option<&str>) -> Value {
    json!({"__typename":"GraphqlSoupEmailAttachment","id":id(100_000 + n * 10 + index),"mimeType":mime_type})
}

fn attached_row(n: u128, types: &[Option<&str>]) -> Value {
    let mut row = row(n);
    row["attachments"] = json!(
        types
            .iter()
            .zip(0..)
            .map(|(mime_type, index)| attachment(n, index, *mime_type))
            .collect::<Vec<_>>()
    );
    row
}

fn attached_seed() -> Value {
    let mut data = seed();
    data["user"]["soup"]["items"] = json!(
        (1..=75)
            .map(|n| attached_row(n, &mime_types(n)))
            .collect::<Vec<_>>()
    );
    data
}

fn with_tree(tree: Value) -> Value {
    let mut filters = filters();
    filters["emailFilter"] = json!({ "tree": tree });
    filters
}

fn kind(kind: &str) -> Value {
    json!({"literal":{"attachment":kind}})
}

fn key(n: u128) -> String {
    format!("{TYPE}:{}", id(n))
}

/// The threads of `numbers` the ALL view lists, newest first by key as the
/// fixture's equal timestamps order them.
fn listed(numbers: impl Iterator<Item = u128>) -> Vec<String> {
    let mut keys = numbers
        // The ALL view lists the two readable inboxes (1 to 70), less the
        // thread without a message (7).
        .filter(|n| *n <= 70 && *n != 7)
        .map(key)
        .collect::<Vec<_>>();
    keys.sort_unstable_by(|a, b| b.cmp(a));
    keys
}

#[test]
fn an_attachment_kind_lists_the_threads_whose_messages_carry_one() {
    pollster::block_on(lists_threads_by_attachment_kind());
}

async fn lists_threads_by_attachment_kind() {
    let mut engine = Engine::new(InMemoryStorage::new());
    write(&mut engine, WITH_ATTACHMENTS, &attached_seed()).await;

    assert_eq!(
        all_keys(&mut engine, with_tree(kind("PDF")), "ALL").await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(5)))
    );
    assert_eq!(
        all_keys(&mut engine, with_tree(kind("IMAGE")), "ALL").await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(7)))
    );
    assert_eq!(
        all_keys(&mut engine, with_tree(kind("DOCUMENT")), "ALL").await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(11)))
    );
    // Kinds OR together, as the Email view's attachment facets send them.
    assert_eq!(
        all_keys(
            &mut engine,
            with_tree(json!({"or":{"left":kind("PDF"),"right":kind("IMAGE")}})),
            "ALL"
        )
        .await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(5) || n.is_multiple_of(7)))
    );
    // And with the Inbox view's facts, as the Inbox tab sends them.
    assert_eq!(
        all_keys(&mut engine, with_tree(kind("PDF")), "INBOX").await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(10)))
    );
    // An attachment of no kind, or with no type, matches none (thread 9).
    for filter in ["PDF", "IMAGE", "DOCUMENT"] {
        let keys = all_keys(&mut engine, with_tree(kind(filter)), "ALL").await;
        assert!(!keys.contains(&key(9)), "{filter}");
    }
}

/// Until the storage has written the attachment facts into the threads it
/// stored before it had them, an attachment list is answered from the
/// server, as on a build without them; other lists stay local.
#[test]
fn an_attachment_list_reads_the_server_until_the_storage_has_the_facts() {
    pollster::block_on(reads_the_server_until_the_facts_are_written());
}

async fn reads_the_server_until_the_facts_are_written() {
    let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill.db");
    let mut storage = database.open("attachment-backfill").unwrap();
    let mut engine = Engine::new(storage);
    write(&mut engine, WITH_ATTACHMENTS, &attached_seed()).await;
    storage = engine.into_storage();
    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage).unwrap();
    storage.try_close().unwrap();

    let mut engine = Engine::new(database.open("attachment-backfill").unwrap());
    let pdf = with_tree(kind("PDF"));
    assert!(matches!(
        read(&mut engine, pdf.clone(), "ALL", None).await,
        PageResult::Unsupported
    ));
    assert!(matches!(
        read(&mut engine, filters(), "ALL", None).await,
        PageResult::MailPage { .. }
    ));

    while !engine.storage().write_attachment_facts().unwrap().done {}
    assert_eq!(
        all_keys(&mut engine, pdf, "ALL").await,
        listed((1..=75).filter(|n: &u128| n.is_multiple_of(5)))
    );
}

/// Nor is a first page of such a list evidence about the threads stored
/// before: a NOT PDF page leaves out PDF threads that, without the fact yet,
/// still match it locally, and marking them would keep them out of the
/// batches and of every list until they are read again.
#[test]
fn a_first_page_reading_the_facts_marks_nothing_until_they_are_written() {
    pollster::block_on(marks_nothing_until_the_facts_are_written());
}

/// The first page of a filter on Mail threads in the view, sorted as
/// reconciliation reads it.
fn filtered_vars(tree: Value) -> Map<String, Value> {
    json!({"input":{"initial":{
        "filters":with_tree(tree), "sortMethod":"UPDATED_AT",
        "sortDirection":"DESC", "emailView":"ALL", "limit":100
    }}})
    .as_object()
    .unwrap()
    .clone()
}

/// Every thread the view shows, newest first by key as the fixture's equal
/// timestamps order them.
fn every_thread() -> Vec<u128> {
    (1..=70).rev().filter(|n| *n != 7).collect()
}

/// A cache holding every thread, as a build without the attachment facts
/// left it, opened by this build.
async fn stored_without_facts(
    database: &cache_turso::TursoMemoryDatabase,
    name: &str,
) -> cache_turso::TursoStorage {
    let vars = filtered_vars(json!({"not":kind("PDF")}));
    let mut engine = Engine::new(database.open(name).unwrap());
    let (query, data, projections) =
        first_page(engine.storage(), "SoupMailBackfill", &vars, &every_thread()).await;
    engine
        .write_query_with_registration_and_projections(
            None,
            None,
            NetworkWrite {
                query: &query,
                operation_name: Some("SoupMailBackfill"),
                variables: &vars,
                data: &data,
                identity: Some(VIEWER),
            },
            projections,
        )
        .await
        .unwrap();
    let mut storage = engine.into_storage();
    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage).unwrap();
    storage.try_close().unwrap();
    database.open(name).unwrap()
}

/// A positive filter's first page stays evidence: a thread without the fact
/// only leaves its window, so an empty PDF page marks the PDF threads the
/// batches so far gave the kind, and no other. A NOT PDF page meanwhile
/// still marks nothing.
#[test]
fn a_positive_first_page_marks_the_threads_already_written() {
    pollster::block_on(positive_page_marks_the_threads_already_written());
}

async fn positive_page_marks_the_threads_already_written() {
    let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill-positive.db");
    let storage = stored_without_facts(&database, "attachment-backfill-positive").await;
    let pdf = filtered_vars(kind("PDF"));
    assert_eq!(first_page_marks(&storage, &pdf, &[]).await, 0);
    let mut marks = 0;
    while marks == 0 {
        assert!(!storage.write_attachment_facts().unwrap().done);
        marks = first_page_marks(&storage, &pdf, &[]).await;
    }
    assert!(storage.attachment_facts_pending());
    let with_pdf = every_thread()
        .into_iter()
        .filter(|n| n.is_multiple_of(5))
        .count();
    assert!(marks < with_pdf, "{marks} of {with_pdf}");
    let not_pdf = every_thread()
        .into_iter()
        .filter(|n| !n.is_multiple_of(5))
        .collect::<Vec<_>>();
    let negated = filtered_vars(json!({"not":kind("PDF")}));
    assert_eq!(first_page_marks(&storage, &negated, &not_pdf[1..]).await, 0);

    while !storage.write_attachment_facts().unwrap().done {}
    assert_eq!(first_page_marks(&storage, &pdf, &[]).await, with_pdf);
}

async fn marks_nothing_until_the_facts_are_written() {
    let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill-page.db");
    let vars = filtered_vars(json!({"not":kind("PDF")}));
    let storage = stored_without_facts(&database, "attachment-backfill-page").await;
    // What the server lists: those without a PDF.
    let not_pdf = every_thread()
        .into_iter()
        .filter(|n| !n.is_multiple_of(5))
        .collect::<Vec<_>>();
    assert_eq!(first_page_marks(&storage, &vars, &not_pdf).await, 0);

    while !storage.write_attachment_facts().unwrap().done {}
    assert_eq!(first_page_marks(&storage, &vars, &not_pdf).await, 0);
    // Once they are, a thread the page leaves out is marked as on any list.
    assert_eq!(first_page_marks(&storage, &vars, &not_pdf[1..]).await, 1);
}

/// How many threads a complete `Soup` first page listing `numbers` marks.
async fn first_page_marks<S: PredicateIndexStorage>(
    storage: &S,
    vars: &Map<String, Value>,
    numbers: &[u128],
) -> usize {
    first_page(storage, "Soup", vars, numbers)
        .await
        .2
        .iter()
        .filter(|mutation| matches!(mutation, ProjectionMutation::MarkIncomplete { .. }))
        .count()
}

/// The query, data and projections of a complete `operation` page listing
/// `numbers` with their attachments, as current hosts project it.
async fn first_page<S: PredicateIndexStorage>(
    storage: &S,
    operation: &str,
    vars: &Map<String, Value>,
    numbers: &[u128],
) -> (String, Value, Vec<ProjectionMutation>) {
    let query = include_str!("reconciliation.graphql")
        .replace("query Soup(", &format!("query {operation}("))
        .replace(
            "properties { id }",
            "properties { id }\n          attachments { __typename id mimeType }",
        );
    let mut data = seed();
    data["user"]["soup"] = json!({
        "items": numbers
            .iter()
            .map(|n| {
                let mut item = attached_row(*n, &mime_types(*n));
                item["properties"] = json!([]);
                item["isFavorited"] = json!(false);
                item
            })
            .collect::<Vec<_>>(),
        "nextCursor": null,
    });
    let schema = cache_core::meta::bundled_schema_ref();
    let projections = projection_updates(schema, storage, &query, Some(operation), vars, &data)
        .await
        .unwrap();
    let projections = crate::properties::augment_authoritative(
        schema,
        storage,
        &query,
        Some(operation),
        vars,
        &data,
        true,
        projections,
    )
    .await
    .unwrap();
    (query, data, projections)
}

#[test]
fn a_pushed_thread_moves_between_attachment_lists() {
    pollster::block_on(moves_pushed_threads());
}

async fn moves_pushed_threads() {
    let mut engine = Engine::new(InMemoryStorage::new());
    write(&mut engine, WITH_ATTACHMENTS, &attached_seed()).await;

    // A new message brings thread 1 a PDF; the whole row arrives, as a push does.
    let mut update = seed();
    update["user"]["soup"]["items"] = json!([attached_row(1, &[Some("application/pdf")])]);
    write(&mut engine, WITH_ATTACHMENTS, &update).await;
    let keys = all_keys(&mut engine, with_tree(kind("PDF")), "ALL").await;
    assert!(keys.contains(&key(1)));

    // A response that reads only a thread's attachments moves it too, and
    // keeps the attachments it does not name out.
    let attachments_only = json!({"user":{"id":VIEWER,"soup":{"items":[
        {"__typename":"GraphqlSoupEmailThread","id":id(10),"attachments":[attachment(10, 5, Some("image/jpeg"))]}
    ]}}});
    write(&mut engine, ATTACHMENTS_ONLY, &attachments_only).await;
    assert!(
        !all_keys(&mut engine, with_tree(kind("PDF")), "ALL")
            .await
            .contains(&key(10))
    );
    assert!(
        all_keys(&mut engine, with_tree(kind("IMAGE")), "ALL")
            .await
            .contains(&key(10))
    );

    // A response that names attachments without their types reads the types
    // the cache already holds: thread 16 gets thread 5's PDF.
    let ids_only = json!({"user":{"id":VIEWER,"soup":{"items":[
        {"__typename":"GraphqlSoupEmailThread","id":id(16),"attachments":[
            {"__typename":"GraphqlSoupEmailAttachment","id":id(100_000 + 5 * 10)}
        ]}
    ]}}});
    write(&mut engine, ATTACHMENT_IDS_ONLY, &ids_only).await;
    assert!(
        all_keys(&mut engine, with_tree(kind("PDF")), "ALL")
            .await
            .contains(&key(16))
    );

    // A whole row without its attachments keeps the ones the cache holds.
    let mut without = seed();
    without["user"]["soup"]["items"] = json!([row(20)]);
    write(&mut engine, QUERY, &without).await;
    assert!(
        all_keys(&mut engine, with_tree(kind("PDF")), "ALL")
            .await
            .contains(&key(20))
    );
}
