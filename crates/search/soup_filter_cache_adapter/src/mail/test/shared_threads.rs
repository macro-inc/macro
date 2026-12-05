//! The Shared view narrowed to a list of thread ids, as Quick Access asks the
//! hosts' `page_current` for it: which of these cached threads are shared with
//! the viewer.

use super::retention::write_current_mail;
use super::*;

/// Rows one page answers, which is the most ids Quick Access asks about.
const MAX_IDS: u128 = 499;
/// What the web's `sharedThreadsFilters` sends for some ids, and the range of
/// a full page of ids that both sides build and check by shape. Its test reads
/// the same file, so a change on either side that the other lacks fails one.
const WEB_FILTERS: &str = include_str!("../../../fixtures/web-shared-threads-email-filter.json");
/// [`QUERY`] with the fields the current Mail profile also reads.
const CURRENT_QUERY: &str = r#"query SharedSeed { user { id emailLinks { id } soup(input: {initial:{limit:100,emailView:ALL}}) { items { __typename id cacheProjection isFavorited ... on GraphqlSoupEmailThread { linkId ownerId inboxVisible isRead isSignal latestInboundMessageTs reminderReturnedAt mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } updatedAt properties { id } } } } } }"#;

fn key(n: u128) -> String {
    format!("{TYPE}:{}", id(n))
}

/// Balanced, so 499 ids stay inside the filter bounds.
fn any_thread(ids: &[String]) -> Value {
    match ids {
        [] => json!({"literal":{"threadId":id(0)}}),
        [only] => json!({"literal":{"threadId":only}}),
        _ => {
            let (left, right) = ids.split_at(ids.len() / 2);
            json!({"or":{"left":any_thread(left),"right":any_thread(right)}})
        }
    }
}

/// The filters the web builds for these threads; it pairs a lone id with the
/// nil id, because the cache looks a set of ids up by index but scans Mail in
/// sort order for one.
fn shared_among(threads: &[u128]) -> Value {
    let mut ids: Vec<String> = threads.iter().copied().map(id).collect();
    if let [only] = ids.as_slice() {
        ids = vec![only.clone(), id(0)];
    }
    let mut filters = filters();
    filters["emailFilter"] = json!({"tree":{"and":{
        "left":{"literal":{"shared":"ONLY"}},
        "right":any_thread(&ids),
    }}});
    filters
}

fn web_fixture() -> Value {
    serde_json::from_str(WEB_FILTERS).unwrap()
}

/// The fixture's cases: the ids asked about, and the filters sent for them.
fn web_cases() -> Vec<(Vec<u128>, Value)> {
    web_fixture()["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
            let threads = case["threadIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| {
                    uuid::Uuid::parse_str(id.as_str().unwrap())
                        .unwrap()
                        .as_u128()
                })
                .collect();
            (threads, case["filters"].clone())
        })
        .collect()
}

/// The fixture's full page of ids, kept as a range.
fn web_full_page() -> Vec<u128> {
    let ids = &web_fixture()["fullPage"]["ids"];
    let bound = |name: &str| u128::from(ids[name].as_u64().unwrap());
    (bound("from")..=bound("to")).collect()
}

/// The thread ids an `or` tree of thread literals matches, in order; panics
/// where the two sides of an `or` differ by more than one id.
fn balanced_thread_ids(expr: &Value) -> Vec<String> {
    if let Some(id) = expr.pointer("/literal/threadId") {
        return vec![id.as_str().unwrap().to_owned()];
    }
    let or = expr.get("or").expect("an or of thread literals");
    let left = balanced_thread_ids(&or["left"]);
    let right = balanced_thread_ids(&or["right"]);
    assert!(left.len().abs_diff(right.len()) <= 1, "unbalanced or");
    [left, right].concat()
}

/// JSON levels as `graphql_soup_filter_input` bounds a filter: a value is one
/// level, and an object or array one more than its deepest member.
fn json_depth(value: &Value) -> usize {
    let deepest = match value {
        Value::Array(values) => values.iter().map(json_depth).max(),
        Value::Object(values) => values.values().map(json_depth).max(),
        _ => return 1,
    };
    1 + deepest.unwrap_or(0)
}

async fn read_shared<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    threads: &[u128],
) -> PageResult {
    read_filters(engine, shared_among(threads), threads.len()).await
}

/// One Mail page of `filters`, as Quick Access asks for it: one row per id.
async fn read_filters<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    filters: Value,
    ids: usize,
) -> PageResult {
    page_current(
        engine,
        "generation",
        filters,
        "UPDATED_AT",
        "DESC",
        u16::try_from(ids).unwrap(),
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

async fn shared<S: PredicateIndexStorage>(engine: &mut Engine<S>, threads: &[u128]) -> Vec<String> {
    keys_of(read_shared(engine, threads).await)
}

fn keys_of(page: PageResult) -> Vec<String> {
    let PageResult::MailPage {
        mut keys,
        next_cursor,
        ..
    } = page
    else {
        panic!("Mail page expected")
    };
    assert_eq!(next_cursor, None, "one page answers every asked-for thread");
    keys.sort();
    keys
}

async fn write_seed<S: PredicateIndexStorage>(engine: &mut Engine<S>, data: &Value) {
    let mut data = data.clone();
    for item in data["user"]["soup"]["items"].as_array_mut().unwrap() {
        item["isFavorited"] = json!(false);
        item["properties"] = json!([]);
    }
    write_current_mail(engine, CURRENT_QUERY, "SharedSeed", &Map::new(), &data).await;
}

async fn shared_threads<S: PredicateIndexStorage>(storage: S) {
    let mut engine = Engine::new(storage);
    assert!(
        matches!(
            read_shared(&mut engine, &[71]).await,
            PageResult::Incomplete { .. }
        ),
        "no identity or inboxes cached yet: nothing is known shared"
    );
    write_seed(&mut engine, &seed()).await;

    // 1 is the viewer's own shared thread, 61 a delegated one never shared, 75
    // another owner's never shared, 999 not cached at all.
    assert_eq!(
        shared(&mut engine, &[1, 60, 61, 71, 72, 75, 999]).await,
        [key(60), key(71), key(72)]
    );
    assert_eq!(shared(&mut engine, &[71]).await, [key(71)], "one id");
    assert!(shared(&mut engine, &[75]).await.is_empty());

    // The filters the web sends, read from the file its own test checks: for
    // one id, a few, and several levels of `or` with some not cached.
    let expected = [
        vec![key(71)],
        vec![key(60), key(71), key(72)],
        vec![key(60), key(71), key(72), key(73), key(74)],
    ];
    let cases = web_cases();
    assert_eq!(cases.len(), expected.len());
    for ((threads, filters), expected) in cases.into_iter().zip(expected) {
        let page = read_filters(&mut engine, filters, threads.len()).await;
        assert_eq!(keys_of(page), expected, "web filters for {threads:?}");
    }

    // The fixture's full page of ids, most of them not cached, fits the
    // filter bounds and one page.
    assert_eq!(
        shared(&mut engine, &web_full_page()).await,
        [key(60), key(71), key(72), key(73), key(74)]
    );

    // A refreshed row without its share drops out.
    let mut revoked = seed();
    revoked["user"]["soup"]["items"] = json!([row(72)]);
    revoked["user"]["soup"]["items"][0]["cacheProjection"] = json!(capsule(72, false));
    write_seed(&mut engine, &revoked).await;
    assert!(shared(&mut engine, &[72]).await.is_empty(), "revoked share");

    // So does one the Shared backfill invalidated: it is no longer known.
    let invalidated = vec![key(73)];
    engine
        .invalidate_keys_with_projections(
            &[EntityKey(invalidated[0].clone().into())],
            crate::properties::current_mutations(dirty_updates(&invalidated)),
        )
        .await
        .unwrap();
    assert!(
        shared(&mut engine, &[73]).await.is_empty(),
        "invalidated row"
    );
    assert_eq!(shared(&mut engine, &[73, 74]).await, [key(74)]);
}

#[test]
fn this_test_builds_the_filters_the_web_sends() {
    let cases = web_cases();
    assert_eq!(
        cases
            .iter()
            .map(|(threads, _)| threads.clone())
            .collect::<Vec<_>>(),
        [
            vec![71],
            vec![1, 60, 61, 71, 72, 75, 999],
            (44..=80).collect(),
        ]
    );
    for (threads, filters) in cases {
        assert_eq!(shared_among(&threads), filters, "{threads:?}");
    }
}

/// The web's test checks its own builder for the same shape.
#[test]
fn a_full_page_of_ids_is_one_balanced_filter_inside_the_depth_bound() {
    let threads = web_full_page();
    assert_eq!(threads, (1..=MAX_IDS).collect::<Vec<_>>());
    let filters = shared_among(&threads);
    let tree = &filters["emailFilter"]["tree"]["and"];
    assert_eq!(tree["left"], json!({"literal":{"shared":"ONLY"}}));
    // Each id once, in order, and no `or` splits its ids unevenly.
    assert_eq!(
        balanced_thread_ids(&tree["right"]),
        threads.iter().copied().map(id).collect::<Vec<_>>()
    );
    assert!(json_depth(&filters) <= graphql_soup_filter_input::MAX_FILTER_DEPTH);
}

#[test]
fn memory_shared_threads_among_ids() {
    pollster::block_on(shared_threads(InMemoryStorage::new()))
}

#[test]
fn turso_shared_threads_among_ids() {
    pollster::block_on(shared_threads(
        cache_turso::TursoStorage::open_in_memory("mail-shared-threads").unwrap(),
    ))
}
