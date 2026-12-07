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

/// Nor is a first page of such a list evidence about a thread stored before
/// until it holds its facts, so the write passes of one write them first.
/// An empty PDF page then marks every PDF thread, a thread the server moved
/// out of the view among them, which would otherwise list locally once the
/// batches gave it the kind, even after the next open.
#[test]
fn a_first_page_reading_the_facts_writes_them_before_it_marks() {
    pollster::block_on(first_page_writes_the_facts_before_it_marks());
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
                channel: None,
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

async fn first_page_writes_the_facts_before_it_marks() {
    let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill-page.db");
    let storage = stored_without_facts(&database, "attachment-backfill-page").await;
    assert!(!storage.write_attachment_facts().unwrap().done);
    let mut engine = Engine::new(storage);
    let with_pdf = every_thread()
        .into_iter()
        .filter(|n| n.is_multiple_of(5))
        .count();
    let pdf = filtered_vars(kind("PDF"));
    assert_eq!(write_first_page(&mut engine, &pdf, &[]).await, with_pdf);
    assert!(!engine.storage().attachment_facts_pending());
    engine.into_storage().try_close().unwrap();

    let mut engine = Engine::new(database.open("attachment-backfill-page").unwrap());
    if let PageResult::MailPage { keys, .. } =
        read(&mut engine, with_tree(kind("PDF")), "ALL", None).await
    {
        assert_eq!(keys, Vec::<String>::new());
    }
}

/// A NOT PDF page marks only the thread it leaves out: without the facts,
/// every PDF thread would sit in its window, and the page would mark them.
#[test]
fn a_negated_first_page_marks_only_what_it_leaves_out() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill-negated.db");
        let storage = stored_without_facts(&database, "attachment-backfill-negated").await;
        let mut engine = Engine::new(storage);
        let not_pdf = every_thread()
            .into_iter()
            .filter(|n| !n.is_multiple_of(5))
            .collect::<Vec<_>>();
        let negated = filtered_vars(json!({"not":kind("PDF")}));
        assert_eq!(
            write_first_page(&mut engine, &negated, &not_pdf[1..]).await,
            1
        );
        assert!(!engine.storage().attachment_facts_pending());
    });
}

/// Reconciliation refuses such a page while the facts are missing, so a
/// write that skipped the passes fails instead of marking by them.
#[test]
fn reconciliation_refuses_a_page_reading_missing_facts() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-backfill-refused.db");
        let storage = stored_without_facts(&database, "attachment-backfill-refused").await;
        let vars = filtered_vars(kind("PDF"));
        let (query, data) = soup_page("Soup", &[]);
        let schema = cache_core::meta::bundled_schema_ref();
        let projections = projection_updates(schema, &storage, &query, Some("Soup"), &vars, &data)
            .await
            .unwrap();
        let refused = crate::properties::augment_authoritative(
            schema,
            &storage,
            &query,
            Some("Soup"),
            &vars,
            &data,
            true,
            projections,
        )
        .await;
        assert!(refused.is_err());
        assert!(storage.attachment_facts_pending());
    });
}

/// A cache holding every thread and a queued mark read of thread 10, a PDF
/// thread, as a build without the attachment facts left it, opened by this
/// build, with every batch written. The last marks thread 10's shadow
/// uncertain of its kinds: it was composed without them.
async fn doubted_thread(
    database: &cache_turso::TursoMemoryDatabase,
    name: &str,
) -> Engine<cache_turso::TursoStorage> {
    let mut engine = Engine::new(stored_without_facts(database, name).await);
    while !engine.storage().write_attachment_facts().unwrap().done {}
    let read = json!({"user":{"id":VIEWER,"soup":{"items":[{"__typename":TYPE,"id":id(10),"isRead":true}]}}});
    super::reconciliation::begin_pending(
        &mut engine,
        "00000000-0000-0000-0000-000000009000",
        &read,
    )
    .await;
    let mut storage = engine.into_storage();
    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage).unwrap();
    storage.try_close().unwrap();
    let engine = Engine::new(database.open(name).unwrap());
    while !engine.storage().write_attachment_facts().unwrap().done {}
    engine
}

/// The threads of the view with a PDF.
fn with_pdf() -> Vec<u128> {
    every_thread()
        .into_iter()
        .filter(|n| n.is_multiple_of(5))
        .collect()
}

/// A page of the ALL view filtered by `filter`, as current hosts read it.
async fn current_page(engine: &mut Engine<cache_turso::TursoStorage>, filter: Value) -> PageResult {
    page_current(
        engine,
        "generation",
        filter,
        "UPDATED_AT",
        "DESC",
        100,
        PageRequest {
            view: "ALL".into(),
            cursor: None,
            through: None,
        },
        &[],
    )
    .await
    .unwrap()
}

/// The keys `current_page` lists.
async fn current_keys(
    engine: &mut Engine<cache_turso::TursoStorage>,
    filter: Value,
) -> Vec<String> {
    let PageResult::MailPage { keys, .. } = current_page(engine, filter).await else {
        panic!("a local Mail page")
    };
    keys
}

/// While a shadow composed before the facts is left, the index leaves its
/// thread out of every kind list, so those lists read the server, as before
/// the facts existed. Once the thread is composed again they are local.
#[test]
fn a_kind_list_reads_the_server_while_a_shadow_lacks_its_kinds() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-doubted-list.db");
        let mut engine = doubted_thread(&database, "attachment-doubted-list").await;
        let pdf = with_tree(kind("PDF"));
        assert!(matches!(
            current_page(&mut engine, pdf.clone()).await,
            PageResult::Unsupported
        ));
        assert!(matches!(
            current_page(&mut engine, filters()).await,
            PageResult::MailPage { .. }
        ));

        // A push of thread 10 composes its shadow again, with its kinds.
        let vars = filtered_vars(json!({"not":kind("PDF")}));
        let (query, data, projections) =
            first_page(engine.storage(), "SoupMailBackfill", &vars, &[10]).await;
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
                    channel: None,
                },
                projections,
            )
            .await
            .unwrap();
        assert_eq!(
            current_keys(&mut engine, pdf).await,
            listed(with_pdf().into_iter())
        );
    });
}

/// A first page that leaves such a thread out is evidence about its stored
/// document all the same. Thread 10 left the view elsewhere while its mark
/// read is queued: the PDF page marks it, and once a later write composes
/// its shadow again it lists in no view, as it would with the facts written
/// before the write was queued.
#[test]
fn a_first_page_decides_a_thread_whose_shadow_lacks_its_kinds() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-doubted-page.db");
        let mut engine = doubted_thread(&database, "attachment-doubted-page").await;
        let others = with_pdf()
            .into_iter()
            .filter(|n| *n != 10)
            .collect::<Vec<_>>();
        assert_eq!(
            write_first_page(&mut engine, &filtered_vars(kind("PDF")), &others).await,
            1
        );
        let unrelated = json!({"user":{"id":VIEWER,"soup":{"items":[{"__typename":TYPE,"id":id(20),"isRead":true}]}}});
        super::reconciliation::begin_pending(
            &mut engine,
            "00000000-0000-0000-0000-000000009001",
            &unrelated,
        )
        .await;
        assert_eq!(
            current_keys(&mut engine, with_tree(kind("PDF"))).await,
            listed(others.into_iter())
        );
        assert!(
            !current_keys(&mut engine, filters())
                .await
                .contains(&key(10))
        );
    });
}

/// A cache holding every thread with its facts and thread 10's stored
/// document as `stored` leaves it (pushed when it changes it), an alias of a
/// local thread key to thread 10 (its create settled), and an edit of thread
/// 10 queued under the local key, which `edit` makes from its stored document
/// with that key. The engine composed the shadow with the edit reaching
/// thread 10 through the alias.
async fn aliased_edit(
    database: &cache_turso::TursoMemoryDatabase,
    name: &str,
    stored: impl FnOnce(&mut predicate_index::IndexDocument),
    edit: impl FnOnce(predicate_index::IndexDocument) -> predicate_index::OptimisticProjectionMutation,
) -> Engine<cache_turso::TursoStorage> {
    let mut storage = stored_without_facts(database, name).await;
    while !storage.write_attachment_facts().unwrap().done {}
    let local = EntityKey::entity(TYPE, &["00000000-0000-0000-0000-00000000a010"]);
    storage
        .put_batch(vec![(
            local.clone(),
            cache_core::identity::alias_record(&EntityKey::entity(TYPE, &[&id(10)])),
        )])
        .await
        .unwrap();
    let Some(ProjectionState::Complete(document)) = storage
        .load_projection_states(&[thread_key()])
        .await
        .unwrap()
        .remove(0)
    else {
        panic!("thread 10's stored document")
    };
    let mut engine = Engine::new(storage);
    let mut edited = document.clone();
    stored(&mut edited);
    if edited != document {
        push_thread(&mut engine, edited.clone()).await;
    }
    edited.record_key = RecordKey::new(local.to_string()).unwrap();
    queue(
        &mut engine,
        "00000000-0000-0000-0000-000000009010",
        &[cache_core::identity::IdentityBinding {
            local_key: local,
            delete_record: false,
            response_path: Vec::new(),
            reference_fields: Vec::new(),
            revalidation_variables: Vec::new(),
        }],
        vec![edit(edited)],
    )
    .await;
    engine
}

/// Queues a write of `mutations` with `identity_bindings`.
async fn queue(
    engine: &mut Engine<cache_turso::TursoStorage>,
    uuid: &str,
    identity_bindings: &[cache_core::identity::IdentityBinding],
    mutations: Vec<predicate_index::OptimisticProjectionMutation>,
) {
    engine
        .begin_optimistic_write_with_projections(
            None,
            BeginOptimisticWrite {
                client_metadata: None,
                uuid,
                query: PARTIAL,
                operation_name: None,
                variables: &Map::new(),
                data: &json!({"user":{"id":VIEWER,"soup":{"items":[]}}}),
                link_patches: &[],
                task_dependency_recipe: None,
                revalidations: &[],
                created_at_ms: 1,
                identity_bindings,
            },
            mutations,
        )
        .await
        .unwrap();
}

/// Queues a mark read of thread 10 under the server's key.
async fn mark_read(engine: &mut Engine<cache_turso::TursoStorage>) {
    let read = json!({"user":{"id":VIEWER,"soup":{"items":[{"__typename":TYPE,"id":id(10),"isRead":true}]}}});
    super::reconciliation::begin_pending(engine, "00000000-0000-0000-0000-000000009011", &read)
        .await;
}

/// Pushes thread 10 with `document` as its projection: the engine composes
/// its shadow from the whole queue as stored, without the aliases.
async fn push_thread(
    engine: &mut Engine<cache_turso::TursoStorage>,
    document: predicate_index::IndexDocument,
) {
    let vars = filtered_vars(json!({"not":kind("PDF")}));
    let (query, data) = soup_page("SoupMailBackfill", &[10]);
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
                channel: None,
            },
            vec![ProjectionMutation::Replace(document)],
        )
        .await
        .unwrap();
}

fn thread_key() -> RecordKey {
    RecordKey::new(key(10)).unwrap()
}

/// What a build without the facts leaves of `engine`'s cache, opened by this
/// build with every batch written: thread 10's shadow, composed before them,
/// is doubted.
async fn forget_and_reopen(
    engine: Engine<cache_turso::TursoStorage>,
    database: &cache_turso::TursoMemoryDatabase,
    name: &str,
) -> Engine<cache_turso::TursoStorage> {
    let mut storage = engine.into_storage();
    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage).unwrap();
    storage.try_close().unwrap();
    let engine = Engine::new(database.open(name).unwrap());
    while !engine.storage().write_attachment_facts().unwrap().done {}
    assert_eq!(
        engine
            .storage()
            .doubted_shadows(&Token::new(item_filter_index::mail::ATTACHMENT_ATTRIBUTE).unwrap())
            .unwrap(),
        vec![thread_key()]
    );
    engine
}

/// The PDF threads but 10.
fn others() -> Vec<u128> {
    with_pdf().into_iter().filter(|n| *n != 10).collect()
}

/// After a write that composes thread 10's shadow no more, it lists in no
/// view, and the PDF list holds the other PDF threads.
async fn assert_left_every_view(engine: &mut Engine<cache_turso::TursoStorage>) {
    let unrelated = json!({"user":{"id":VIEWER,"soup":{"items":[{"__typename":TYPE,"id":id(20),"isRead":true}]}}});
    super::reconciliation::begin_pending(
        engine,
        "00000000-0000-0000-0000-000000009012",
        &unrelated,
    )
    .await;
    assert_eq!(
        current_keys(engine, with_tree(kind("PDF"))).await,
        listed(others().into_iter())
    );
    assert!(!current_keys(engine, filters()).await.contains(&key(10)));
}

/// The distinct attributes of `document`, as the attribute limit counts them.
fn attributes(document: &predicate_index::IndexDocument) -> usize {
    document
        .exact_facts
        .iter()
        .map(|fact| &fact.attribute)
        .chain(document.integer_facts.iter().map(|fact| &fact.attribute))
        .chain(document.sort_facts.iter().map(|fact| &fact.attribute))
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// A patch of `document`'s exact attributes: each to its values, none
/// removing it.
fn exact_patch(
    document: &predicate_index::IndexDocument,
    exact: Vec<(&str, Vec<predicate_index::ExactValue>)>,
) -> predicate_index::OptimisticProjectionMutation {
    predicate_index::OptimisticProjectionMutation::Patch {
        record_key: document.record_key.clone(),
        profile: document.profile.clone(),
        partition: document.partition.clone(),
        exact: exact
            .into_iter()
            .map(|(attribute, values)| predicate_index::ExactAttributePatch {
                attribute: Token::new(attribute).unwrap(),
                values,
            })
            .collect(),
        integers: Vec::new(),
        sorts: Vec::new(),
    }
}

/// The server applies a write queued under a local key to the thread the
/// key's settled create named, and the engine composed the shadow from it.
/// Thread 10's edit under its local key replaced its PDF with an image (kinds
/// of its own, which the open keeps), and its mark read is queued under the
/// server's key: a PDF page that leaves it out is explained by the edit, so
/// it marks nothing, and the thread still lists.
#[test]
fn a_first_page_replays_a_doubted_thread_through_its_local_key() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-doubted-alias.db");
        let name = "attachment-doubted-alias";
        let mut engine = aliased_edit(
            &database,
            name,
            |_| {},
            |mut edited| {
                edited.exact_facts.retain(|fact| {
                    fact.attribute.as_str() != item_filter_index::mail::ATTACHMENT_ATTRIBUTE
                });
                edited.exact_facts.push(predicate_index::ExactFact {
                    attribute: Token::new(item_filter_index::mail::ATTACHMENT_ATTRIBUTE).unwrap(),
                    value: item_filter_index::mail::attachment_value(
                        item_filter_index::mail::AttachmentKind::Image,
                    ),
                });
                edited.canonicalize();
                predicate_index::OptimisticProjectionMutation::Replace(edited)
            },
        )
        .await;
        mark_read(&mut engine).await;
        let mut engine = forget_and_reopen(engine, &database, name).await;
        assert_eq!(
            write_first_page(&mut engine, &filtered_vars(kind("PDF")), &others()).await,
            0
        );
        assert!(
            current_keys(&mut engine, filters())
                .await
                .contains(&key(10))
        );
    });
}

/// A push composes a shadow from the queue as stored, without the aliases.
/// Thread 10's edit under its local key moved only its sort times, and a push
/// of thread 10 composed its shadow from its mark read alone; then the thread
/// left the view elsewhere. Every prefix of the writes as the server applies
/// them keeps it in the PDF list, so a PDF page that leaves it out marks it,
/// and once a later write composes its shadow again it lists in no view.
#[test]
fn a_first_page_decides_a_doubted_thread_a_push_composed() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-doubted-push.db");
        let name = "attachment-doubted-push";
        let mut engine = aliased_edit(
            &database,
            name,
            |_| {},
            |edited| predicate_index::OptimisticProjectionMutation::Patch {
                sorts: edited
                    .sort_facts
                    .iter()
                    .map(|fact| predicate_index::IntegerFact {
                        attribute: fact.attribute.clone(),
                        value: fact.value + 1,
                    })
                    .collect(),
                record_key: edited.record_key,
                profile: edited.profile,
                partition: edited.partition,
                exact: Vec::new(),
                integers: Vec::new(),
            },
        )
        .await;
        mark_read(&mut engine).await;
        let vars = filtered_vars(json!({"not":kind("PDF")}));
        let (query, data, projections) =
            first_page(engine.storage(), "SoupMailBackfill", &vars, &[10]).await;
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
                    channel: None,
                },
                projections,
            )
            .await
            .unwrap();
        let mut engine = forget_and_reopen(engine, &database, name).await;
        assert_eq!(
            write_first_page(&mut engine, &filtered_vars(kind("PDF")), &others()).await,
            1
        );
        assert_left_every_view(&mut engine).await;
    });
}

/// A push composes the whole queue, so a write past the attribute limit that
/// a later one undoes leaves its shadow complete. Thread 10's stored document
/// holds one attribute fewer than the limit; its edit under its local key
/// drops one, two writes under the server's key add two and drop one of
/// them, and a push of thread 10 composed its shadow from those two, at the
/// limit; then the thread left the view elsewhere. Every prefix of the writes
/// as the server applies them keeps it in the PDF list, so a PDF page that
/// leaves it out marks it.
#[test]
fn a_first_page_decides_a_doubted_thread_a_push_composed_at_the_limit() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("attachment-doubted-limit.db");
        let name = "attachment-doubted-limit";
        let set = || vec![predicate_index::ExactValue::utf8("set").unwrap()];
        let mut full = None;
        let mut engine = aliased_edit(
            &database,
            name,
            |stored| {
                let mut index = 0;
                while attributes(stored) < predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT - 1 {
                    stored.exact_facts.push(predicate_index::ExactFact {
                        attribute: Token::new(format!("prop-{index}")).unwrap(),
                        value: predicate_index::ExactValue::utf8("set").unwrap(),
                    });
                    index += 1;
                }
                stored.canonicalize();
                full = Some(stored.clone());
            },
            |edited| exact_patch(&edited, vec![("prop-0", Vec::new())]),
        )
        .await;
        let thread = full.unwrap();
        queue(
            &mut engine,
            "00000000-0000-0000-0000-000000009013",
            &[],
            vec![exact_patch(
                &thread,
                vec![("added-0", set()), ("added-1", set())],
            )],
        )
        .await;
        queue(
            &mut engine,
            "00000000-0000-0000-0000-000000009014",
            &[],
            vec![exact_patch(&thread, vec![("added-0", Vec::new())])],
        )
        .await;
        push_thread(&mut engine, thread).await;
        let Some(predicate_index::OptimisticProjectionState::Complete(shadow)) = engine
            .storage()
            .load_optimistic_projections(&[thread_key()])
            .await
            .unwrap()
            .remove(0)
            .map(|shadow| shadow.state)
        else {
            panic!("thread 10's complete shadow")
        };
        assert_eq!(
            attributes(&shadow),
            predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT
        );
        let mut engine = forget_and_reopen(engine, &database, name).await;
        assert_eq!(
            write_first_page(&mut engine, &filtered_vars(kind("PDF")), &others()).await,
            1
        );
        assert_left_every_view(&mut engine).await;
    });
}

/// The write passes of an empty PDF first page, the most reconciliation
/// checks, with N and 2N PDF threads (`MAIL_DOUBTED_THREADS`, default 250
/// and 500) with queued mark reads, one write per thread or one for all:
/// their shadows certain of their kinds (the steady state), then doubted
/// (after the batches of a cache whose writes were queued without the
/// facts). Not a regular test: run in release with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement: run in release with --ignored --nocapture"]
fn doubted_first_page_cost_at_n_and_2n() {
    let sizes = std::env::var_os("MAIL_DOUBTED_THREADS").map_or_else(
        || vec![250, 500],
        |sizes| {
            sizes
                .to_str()
                .unwrap()
                .split(',')
                .map(|size| size.parse().unwrap())
                .collect()
        },
    );
    for (threads, bulk, doubted) in sizes.into_iter().flat_map(|threads| {
        [(false, false), (false, true), (true, false), (true, true)]
            .map(|(bulk, doubted)| (threads, bulk, doubted))
    }) {
        {
            pollster::block_on(async {
                let name = format!("attachment-doubted-cost-{threads}-{bulk}-{doubted}");
                let database = cache_turso::TursoMemoryDatabase::new(format!("{name}.db"));
                let numbers = (1..=threads).map(|n: u128| n * 5).collect::<Vec<_>>();
                let vars = filtered_vars(json!({"not":kind("PDF")}));
                let mut engine = Engine::new(database.open(&name).unwrap());
                // Every thread in the view: the fixture's rows past 70 are in
                // a link the viewer does not hold.
                let (query, mut data) = soup_page("SoupMailBackfill", &numbers);
                for item in data["user"]["soup"]["items"].as_array_mut().unwrap() {
                    item["linkId"] = json!(id(1000));
                    item["ownerId"] = json!(VIEWER);
                }
                let projections =
                    page_projections(engine.storage(), "SoupMailBackfill", &vars, &query, &data)
                        .await;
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
                            channel: None,
                        },
                        projections,
                    )
                    .await
                    .unwrap();
                let mut storage = engine.into_storage();
                if doubted {
                    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage)
                        .unwrap();
                    storage.try_close().unwrap();
                    storage = database.open(&name).unwrap();
                }
                while !storage.write_attachment_facts().unwrap().done {}
                let mut engine = Engine::new(storage);
                let writes = if bulk {
                    vec![numbers.clone()]
                } else {
                    numbers.iter().map(|n| vec![*n]).collect()
                };
                for (index, write) in writes.iter().enumerate() {
                    let items = write
                        .iter()
                        .map(|n| json!({"__typename":TYPE,"id":id(*n),"isRead":true}))
                        .collect::<Vec<_>>();
                    let read = json!({"user":{"id":VIEWER,"soup":{"items":items}}});
                    super::reconciliation::begin_pending(
                        &mut engine,
                        &uuid::Uuid::from_u128(0x9000_0000 + index as u128).to_string(),
                        &read,
                    )
                    .await;
                }
                if doubted {
                    let mut storage = engine.into_storage();
                    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage)
                        .unwrap();
                    storage.try_close().unwrap();
                    engine = Engine::new(database.open(&name).unwrap());
                    while !engine.storage().write_attachment_facts().unwrap().done {}
                }
                let marked_doubted = engine
                    .storage()
                    .doubted_shadows(
                        &Token::new(item_filter_index::mail::ATTACHMENT_ATTRIBUTE).unwrap(),
                    )
                    .unwrap()
                    .len();
                let (query, data) = soup_page("Soup", &[]);
                let pdf = filtered_vars(kind("PDF"));
                let response = WriteResponse::new(
                    cache_core::meta::bundled_schema_ref(),
                    &query,
                    Some("Soup"),
                    &pdf,
                    &data,
                );
                let started = std::time::Instant::now();
                let projections = crate::write_passes(&mut engine, &response, true, Vec::new())
                    .await
                    .unwrap();
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                let marks = projections
                    .iter()
                    .filter(|mutation| {
                        matches!(mutation, ProjectionMutation::MarkIncomplete { .. })
                    })
                    .count();
                println!(
                    "threads={threads} writes={} doubted={marked_doubted} write_passes_ms={ms:.2} marks={marks}",
                    writes.len()
                );
            });
        }
    }
}

/// Writes a complete `Soup` first page listing `numbers` as a host does,
/// through the write passes, and returns how many threads it marks.
async fn write_first_page(
    engine: &mut Engine<cache_turso::TursoStorage>,
    vars: &Map<String, Value>,
    numbers: &[u128],
) -> usize {
    let (query, data) = soup_page("Soup", numbers);
    let response = WriteResponse::new(
        cache_core::meta::bundled_schema_ref(),
        &query,
        Some("Soup"),
        vars,
        &data,
    );
    let projections = crate::write_passes(engine, &response, true, Vec::new())
        .await
        .unwrap();
    let marks = projections
        .iter()
        .filter(|mutation| matches!(mutation, ProjectionMutation::MarkIncomplete { .. }))
        .count();
    engine
        .write_query_with_registration_and_projections(
            None,
            None,
            NetworkWrite {
                query: &query,
                operation_name: Some("Soup"),
                variables: vars,
                data: &data,
                identity: Some(VIEWER),
                channel: None,
            },
            projections,
        )
        .await
        .unwrap();
    marks
}

/// The query and data of a complete `operation` page listing `numbers` with
/// their attachments.
fn soup_page(operation: &str, numbers: &[u128]) -> (String, Value) {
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
    (query, data)
}

/// The query, data and projections of a complete `operation` page listing
/// `numbers` with their attachments, as current hosts project it.
async fn first_page<S: PredicateIndexStorage>(
    storage: &S,
    operation: &str,
    vars: &Map<String, Value>,
    numbers: &[u128],
) -> (String, Value, Vec<ProjectionMutation>) {
    let (query, data) = soup_page(operation, numbers);
    let projections = page_projections(storage, operation, vars, &query, &data).await;
    (query, data, projections)
}

/// The projections of `operation`'s page `data`, as current hosts project it.
async fn page_projections<S: PredicateIndexStorage>(
    storage: &S,
    operation: &str,
    vars: &Map<String, Value>,
    query: &str,
    data: &Value,
) -> Vec<ProjectionMutation> {
    let schema = cache_core::meta::bundled_schema_ref();
    let projections = projection_updates(schema, storage, query, Some(operation), vars, data)
        .await
        .unwrap();
    crate::properties::augment_authoritative(
        schema,
        storage,
        query,
        Some(operation),
        vars,
        data,
        true,
        projections,
    )
    .await
    .unwrap()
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
