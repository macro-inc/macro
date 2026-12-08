//! Date property values become the sort facts date sorts read, with the
//! markers that say the facts are current (`date_sort_fence`).

use super::*;
use cache_core::predicate::PredicateQueryResult;
use cache_core::value::{CacheValue, EntityKey, Record};
use item_filter_index::properties::{
    date_day_attribute, date_facts_marker, date_instant_attribute, date_sort_fence,
    document_date_facts_marker,
};
use predicate_index::{
    IndexDocument, IndexQuery, IntegerFact, PartitionPredicate, PredicateExpr, SortDirection,
    SortKey, SortKeyPrimary, ValidatedIndexQuery,
};

const DATES: &str = include_str!("dates.graphql");
const SET_DATE: &str = include_str!("set_date.graphql");
/// 2026-11-18T00:00:00Z in microseconds.
const NOV_18: i64 = 1_794_960_000_000_000;
const HOUR: i64 = 3_600_000_000;

fn project(n: u128) -> RecordKey {
    RecordKey::new(format!("GraphqlSoupProject:{}", id(n))).unwrap()
}

fn date(definition: u128, row: u128, value: Value) -> Value {
    json!({"id": id(row), "propertyDefinitionId": id(definition), "value": value})
}

fn date_value(value: &str, has_time: bool) -> Value {
    json!({"__typename": "GraphqlDatePropertyValue", "value": value, "hasTime": has_time})
}

fn page(items: Vec<(u128, Vec<Value>)>) -> Value {
    let items = items
        .into_iter()
        .map(|(n, properties)| {
            json!({
                "__typename": "GraphqlSoupProject", "id": id(n), "isFavorited": false,
                "cacheProjection": null, "ownerId": VIEWER, "parentId": null,
                "createdAt": "2025-01-01T00:00:00Z", "updatedAt": format!("2025-01-0{}T00:00:00Z", n - 99),
                "notifications": [], "properties": properties,
            })
        })
        .collect::<Vec<_>>();
    json!({"user": {"id": VIEWER, "soup": {"items": items}}})
}

fn record(value: CacheValue) -> Record {
    let mut record = Record::default();
    record
        .fields
        .insert("propertyDefinitionId".into(), CacheValue::String(id(3)));
    record.fields.insert("value".into(), value);
    record
}

fn date_object(fields: &[(&str, CacheValue)]) -> CacheValue {
    CacheValue::Object(
        [(
            "__typename".to_owned(),
            CacheValue::String("GraphqlDatePropertyValue".into()),
        )]
        .into_iter()
        .chain(
            fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone())),
        )
        .collect(),
    )
}

fn derived(value: CacheValue) -> Result<(Vec<IntegerFact>, bool), ()> {
    let key = EntityKey::entity("GraphqlProperty", &[&id(3001)]);
    let (_, facts) = prepare::row_facts(&key, &record(value))?;
    let marked = facts.exact.contains(&date_facts_marker(Uuid::from_u128(3)));
    Ok((facts.sorts, marked))
}

fn instant(value: i64) -> Vec<IntegerFact> {
    vec![IntegerFact {
        attribute: date_instant_attribute(Uuid::from_u128(3)),
        value,
    }]
}

fn day(value: i64) -> Vec<IntegerFact> {
    vec![IntegerFact {
        attribute: date_day_attribute(Uuid::from_u128(3)),
        value,
    }]
}

#[test]
fn row_facts_follow_the_servers_whole_day_rule() {
    let text = |value: &str| CacheValue::String(value.into());
    let with_time = |value: &str, has_time: bool| {
        date_object(&[
            ("value", text(value)),
            ("hasTime", CacheValue::Bool(has_time)),
        ])
    };
    let cases = [
        (
            with_time("2026-11-18T09:30:00Z", true),
            instant(NOV_18 + 9 * HOUR + HOUR / 2),
        ),
        (with_time("2026-11-18T00:00:00Z", false), day(NOV_18)),
        (with_time("2026-11-18T00:00:00Z", true), instant(NOV_18)),
        // Without a time but not at UTC midnight: the server keeps its instant.
        (
            with_time("2026-11-18T09:30:00Z", false),
            instant(NOV_18 + 9 * HOUR + HOUR / 2),
        ),
        // Midnight UTC written with an offset is still a whole day.
        (with_time("2026-11-18T05:30:00+05:30", false), day(NOV_18)),
    ];
    for (value, expected) in cases {
        assert_eq!(derived(value.clone()), Ok((expected, true)), "{value:?}");
    }
    // An empty value: no date, and its facts are known.
    assert_eq!(derived(CacheValue::Null), Ok((vec![], true)));
    // At midnight with no `hasTime` it could be either: no fact, no marker.
    assert_eq!(
        derived(date_object(&[("value", text("2026-11-18T00:00:00Z"))])),
        Ok((vec![], false))
    );
    assert_eq!(
        derived(date_object(&[("value", text("2026-11-18T09:30:00Z"))])),
        Ok((instant(NOV_18 + 9 * HOUR + HOUR / 2), true))
    );
    // A selection without the date leaves it unknown.
    assert_eq!(derived(date_object(&[])), Ok((vec![], false)));
    // Malformed values make the document incomplete, as other rows do.
    assert_eq!(
        derived(date_object(&[("value", text("next tuesday"))])),
        Err(())
    );
    assert_eq!(
        derived(date_object(&[
            ("value", text("2026-11-18T00:00:00Z")),
            ("hasTime", text("yes")),
        ])),
        Err(())
    );
    assert_eq!(
        derived(date_object(&[("value", CacheValue::Bool(true))])),
        Err(())
    );
}

async fn document<S: PredicateIndexStorage>(engine: &Engine<S>, key: RecordKey) -> IndexDocument {
    match engine
        .storage()
        .load_projection_states(&[key])
        .await
        .unwrap()
        .pop()
        .flatten()
    {
        Some(cache_core::predicate::ProjectionState::Complete(document)) => document,
        state => panic!("complete document expected, got {state:?}"),
    }
}

fn date_facts(document: &IndexDocument) -> Vec<IntegerFact> {
    document
        .sort_facts
        .iter()
        .filter(|fact| item_filter_index::properties::is_property_sort_attribute(&fact.attribute))
        .cloned()
        .collect()
}

fn query(predicate: PredicateExpr, sort_key: Option<SortKey>) -> ValidatedIndexQuery {
    ValidatedIndexQuery::new(IndexQuery {
        profile: vocabulary::profile_v6(),
        partitions: vec![PartitionPredicate {
            partition: vocabulary::project_partition(),
            predicate,
        }],
        sort_attribute: vocabulary::updated_at(),
        sort_direction: if sort_key.is_some() {
            SortDirection::Asc
        } else {
            SortDirection::Desc
        },
        tie_break_direction: SortDirection::Desc,
        limit: 100,
        sort_key,
    })
    .unwrap()
}

/// The documents [`date_sort_fence`] finds for definition `n`.
async fn fenced<S: PredicateIndexStorage>(engine: &mut Engine<S>, n: u128) -> Vec<RecordKey> {
    match engine
        .query_predicate_index(&query(date_sort_fence(Uuid::from_u128(n)), None))
        .await
        .unwrap()
        .value
    {
        PredicateQueryResult::Complete(keys) | PredicateQueryResult::Optimistic(keys) => keys,
        PredicateQueryResult::Incomplete => panic!("incomplete"),
    }
}

fn set_vars(project: u128, definition: u128) -> Map<String, Value> {
    json!({"input": {"entityType": "PROJECT", "entityId": id(project), "propertyDefinitionId": id(definition)}})
        .as_object()
        .unwrap()
        .clone()
}

#[test]
fn pages_and_value_writes_keep_date_facts_current() {
    pollster::block_on(async {
        let mut engine =
            Engine::new(cache_turso::TursoStorage::open_in_memory("property-dates").unwrap());
        let first = page(vec![(
            100,
            vec![
                date(3, 3001, date_value("2026-11-18T00:00:00Z", false)),
                date(4, 4001, date_value("2026-11-18T09:00:00Z", true)),
                property(1, 11),
            ],
        )]);
        write(&mut engine, DATES, &Map::new(), &first, VIEWER).await;
        let stored = document(&engine, project(100)).await;
        assert_eq!(
            date_facts(&stored),
            vec![
                IntegerFact {
                    attribute: date_instant_attribute(Uuid::from_u128(4)),
                    value: NOV_18 + 9 * HOUR,
                },
                IntegerFact {
                    attribute: date_day_attribute(Uuid::from_u128(3)),
                    value: NOV_18,
                },
            ]
        );
        for marker in [
            document_date_facts_marker(),
            date_facts_marker(Uuid::from_u128(3)),
            date_facts_marker(Uuid::from_u128(4)),
        ] {
            assert!(stored.exact_facts.contains(&marker), "{marker:?}");
        }
        assert!(fenced(&mut engine, 3).await.is_empty());

        // A value write replaces that definition's facts only.
        write(
            &mut engine,
            SET_DATE,
            &set_vars(100, 3),
            &json!({"setEntityProperty": date(3, 3001, date_value("2026-11-19T08:00:00Z", true))}),
            VIEWER,
        )
        .await;
        let stored = document(&engine, project(100)).await;
        assert_eq!(
            date_facts(&stored),
            vec![
                IntegerFact {
                    attribute: date_instant_attribute(Uuid::from_u128(3)),
                    value: NOV_18 + 32 * HOUR,
                },
                IntegerFact {
                    attribute: date_instant_attribute(Uuid::from_u128(4)),
                    value: NOV_18 + 9 * HOUR,
                },
            ]
        );
        assert!(fenced(&mut engine, 3).await.is_empty());

        // Clearing it keeps the marker, with no date.
        write(
            &mut engine,
            SET_DATE,
            &set_vars(100, 3),
            &json!({"setEntityProperty": date(3, 3001, Value::Null)}),
            VIEWER,
        )
        .await;
        let stored = document(&engine, project(100)).await;
        assert_eq!(date_facts(&stored).len(), 1);
        assert!(fenced(&mut engine, 3).await.is_empty());

        // A snapshot without a definition drops its facts and marker.
        write(
            &mut engine,
            DATES,
            &Map::new(),
            &page(vec![(100, vec![property(1, 11)])]),
            VIEWER,
        )
        .await;
        let stored = document(&engine, project(100)).await;
        assert!(date_facts(&stored).is_empty());
        assert!(
            !stored
                .exact_facts
                .contains(&date_facts_marker(Uuid::from_u128(4)))
        );
        assert!(stored.exact_facts.contains(&document_date_facts_marker()));
        assert!(fenced(&mut engine, 4).await.is_empty());
    });
}

#[test]
fn a_sort_key_reads_the_derived_facts() {
    pollster::block_on(async {
        let mut engine =
            Engine::new(cache_turso::TursoStorage::open_in_memory("property-date-sort").unwrap());
        let items = page(vec![
            (
                100,
                vec![date(3, 3001, date_value("2026-11-19T00:00:00Z", false))],
            ),
            (
                101,
                vec![date(3, 3002, date_value("2026-11-18T20:00:00Z", true))],
            ),
            (102, vec![]),
            (103, vec![date(3, 3004, Value::Null)]),
        ]);
        write(&mut engine, DATES, &Map::new(), &items, VIEWER).await;
        let sort_key = |offset| SortKey {
            primary: SortKeyPrimary::Date {
                instant: date_instant_attribute(Uuid::from_u128(3)),
                whole_day: date_day_attribute(Uuid::from_u128(3)),
                whole_day_offset_minutes: offset,
            },
            direction: SortDirection::Asc,
            secondary: vocabulary::updated_at(),
            index: None,
        };
        // In UTC the whole day of the 19th starts after 20:00 on the 18th;
        // 300 minutes behind UTC, it starts at 05:00 UTC on the 19th; 300
        // ahead, at 19:00 UTC on the 18th, before the timed value. Undated
        // projects follow, latest update first.
        for (offset, first) in [(0, 101), (-300, 101), (300, 100)] {
            let second = if first == 100 { 101 } else { 100 };
            assert_eq!(
                engine
                    .query_predicate_index(&query(PredicateExpr::All, Some(sort_key(offset))))
                    .await
                    .unwrap()
                    .value,
                PredicateQueryResult::Complete(vec![
                    project(first),
                    project(second),
                    project(103),
                    project(102),
                ]),
                "offset {offset}"
            );
        }
        assert!(fenced(&mut engine, 3).await.is_empty());
    });
}

#[test]
fn documents_a_build_without_the_facts_wrote_are_fenced() {
    pollster::block_on(async {
        let mut engine =
            Engine::new(cache_turso::TursoStorage::open_in_memory("property-date-fence").unwrap());
        let items = page(vec![
            (
                100,
                vec![date(3, 3001, date_value("2026-11-19T00:00:00Z", false))],
            ),
            (
                101,
                vec![date(3, 3002, date_value("2026-11-18T20:00:00Z", true))],
            ),
        ]);
        write(&mut engine, DATES, &Map::new(), &items, VIEWER).await;
        let mut stored = document(&engine, project(100)).await;
        // A build without the facts replaces a snapshot whole: no markers,
        // and the stale date facts it does not know stay.
        stored.exact_facts.retain(|fact| {
            fact != &document_date_facts_marker() && fact != &date_facts_marker(Uuid::from_u128(3))
        });
        let mut changed = document(&engine, project(101)).await;
        // One that changes a value removes that definition's row facts and
        // writes its own: the marker goes.
        changed
            .exact_facts
            .retain(|fact| fact != &date_facts_marker(Uuid::from_u128(3)));
        engine
            .put_records_with_projections(
                None,
                vec![],
                vec![
                    cache_core::predicate::ProjectionMutation::Replace(stored),
                    cache_core::predicate::ProjectionMutation::Replace(changed),
                ],
            )
            .await
            .unwrap();
        assert_eq!(
            fenced(&mut engine, 3).await,
            vec![project(101), project(100)]
        );
        // A definition neither has a row of is fenced only by the document
        // marker.
        assert_eq!(fenced(&mut engine, 9).await, vec![project(100)]);
    });
}

#[test]
fn optimistic_date_writes_patch_an_instant_and_fence_anything_else() {
    pollster::block_on(async {
        let mut engine = Engine::new(
            cache_turso::TursoStorage::open_in_memory("property-date-optimism").unwrap(),
        );
        let items = page(vec![(
            100,
            vec![date(3, 3001, date_value("2026-11-19T00:00:00Z", false))],
        )]);
        write(&mut engine, DATES, &Map::new(), &items, VIEWER).await;
        let patch = |data: Value| {
            let engine = &engine;
            async move {
                augment_optimistic(
                    cache_core::meta::bundled_schema_ref(),
                    engine.storage(),
                    SET_DATE,
                    None,
                    &set_vars(100, 3),
                    &json!({"setEntityProperty": data}),
                    vec![],
                )
                .await
                .unwrap()
            }
        };
        let timed = patch(date(3, 3001, date_value("2026-11-20T10:00:00Z", true))).await;
        let [OptimisticProjectionMutation::Patch { exact, sorts, .. }] = timed.as_slice() else {
            panic!("one patch expected: {timed:?}")
        };
        assert_eq!(sorts, &instant(NOV_18 + 58 * HOUR));
        assert!(exact.iter().any(|patch| {
            patch
                .values
                .contains(&date_facts_marker(Uuid::from_u128(3)).value)
        }));

        for value in [date_value("2026-11-20T00:00:00Z", false), Value::Null] {
            let other = patch(date(3, 3001, value)).await;
            let [OptimisticProjectionMutation::Patch { exact, sorts, .. }] = other.as_slice()
            else {
                panic!("one patch expected: {other:?}")
            };
            assert!(sorts.is_empty());
            let row = exact
                .iter()
                .find(|patch| patch.attribute == facts::row_attribute(Uuid::from_u128(3)))
                .unwrap();
            assert!(
                !row.values
                    .contains(&date_facts_marker(Uuid::from_u128(3)).value)
            );
        }

        // Queued, the whole-day write keeps date sorts off the local index
        // until it settles.
        let data =
            json!({"setEntityProperty": date(3, 3001, date_value("2026-11-20T00:00:00Z", false))});
        let projections = patch(data["setEntityProperty"].clone()).await;
        engine
            .enqueue_optimistic_mutation_with_projections(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-7000-8000-000000000003",
                    query: SET_DATE,
                    operation_name: None,
                    variables: &set_vars(100, 3),
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
                MutationClaimRequest {
                    owner: "runner".into(),
                    now_ms: 0,
                    lease_expires_at_ms: 1000,
                },
                projections,
            )
            .await
            .unwrap();
        assert_eq!(fenced(&mut engine, 3).await, vec![project(100)]);
    });
}

/// The batches that give a cache written before the facts existed its date
/// facts derive what a projection of the same records writes.
#[test]
fn the_backfill_writes_what_the_projection_writes() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("property-dates-backfill.db");
        let mut engine = Engine::new(database.open("property-dates-backfill").unwrap());
        let items = page(vec![
            (
                100,
                vec![
                    date(3, 3001, date_value("2026-11-18T00:00:00Z", false)),
                    date(4, 4001, date_value("2026-11-18T09:00:00Z", true)),
                    property(1, 11),
                ],
            ),
            (101, vec![date(3, 3002, Value::Null)]),
            (
                102,
                vec![date(3, 3003, date_value("2026-11-19T00:00:00Z", true))],
            ),
            (103, vec![]),
        ]);
        write(&mut engine, DATES, &Map::new(), &items, VIEWER).await;
        let mut projected = Vec::new();
        for n in 100..=103 {
            projected.push(document(&engine, project(n)).await);
        }
        let mut storage = engine.into_storage();
        cache_turso::migration_test_hooks::forget_date_facts(&mut storage).unwrap();
        storage.try_close().unwrap();

        let mut engine = Engine::new(database.open("property-dates-backfill").unwrap());
        let token = date_day_attribute(Uuid::from_u128(3));
        assert!(engine.storage().backfilling(&token));
        assert_eq!(
            fenced(&mut engine, 3).await.len(),
            4,
            "every document is fenced until its facts are written"
        );
        engine.storage().finish_backfill(&token).unwrap();
        assert!(!engine.storage().backfilling(&token));
        for (n, expected) in (100..=103).zip(projected) {
            assert_eq!(document(&engine, project(n)).await, expected, "{n}");
        }
        assert!(fenced(&mut engine, 3).await.is_empty());
    });
}

/// What the batches cost over a native file cache of 20,000 documents with
/// eleven property rows each, four of them dates. Run with `--release --ignored --nocapture`.
#[test]
#[ignore = "measurement: the date facts backfill over a production-size cache"]
fn date_facts_backfill_cost() {
    let count: u128 = 20_000;
    let directory = std::env::temp_dir().join(format!("date-backfill-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("cache.db");
    pollster::block_on(async {
        let database = cache_turso::TursoFileDatabase::new(&path).unwrap();
        let mut engine = Engine::new(database.open("date-backfill").unwrap());
        let row = |document: u128, definition: u128, value: Value| json!({"id": id(document * 100 + definition), "propertyDefinitionId": id(definition), "value": value});
        let mut start = 0;
        while start < count {
            let items = (start..(start + 500).min(count))
                .map(|n| {
                    let mut properties = (1..=7)
                        .map(|definition| {
                            row(n, definition, json!({"__typename": "GraphqlSelectOptionPropertyValue", "optionIds": [id(1000 + n % 5)]}))
                        })
                        .collect::<Vec<_>>();
                    properties.push(row(n, 8, date_value("2026-11-18T00:00:00Z", false)));
                    properties.push(row(n, 9, date_value("2026-11-18T09:30:00Z", true)));
                    properties.push(row(n, 10, Value::Null));
                    properties.push(row(n, 11, date_value("2026-12-01T00:00:00Z", false)));
                    json!({
                        "__typename": "GraphqlSoupProject", "id": id(1_000_000 + n), "isFavorited": false,
                        "cacheProjection": null, "ownerId": VIEWER, "parentId": null,
                        "createdAt": "2025-01-01T00:00:00Z", "updatedAt": "2025-01-02T00:00:00Z",
                        "notifications": [], "properties": properties,
                    })
                })
                .collect::<Vec<_>>();
            let page = json!({"user": {"id": VIEWER, "soup": {"items": items}}});
            write(&mut engine, DATES, &Map::new(), &page, VIEWER).await;
            start += 500;
        }
        let mut storage = engine.into_storage();
        cache_turso::migration_test_hooks::forget_date_facts(&mut storage).unwrap();
        storage.try_close().unwrap();

        let opened = std::time::Instant::now();
        let storage = database.open("date-backfill").unwrap();
        let open = opened.elapsed();
        let token = date_day_attribute(Uuid::from_u128(8));
        let mut batches = Vec::new();
        let total = std::time::Instant::now();
        while storage.backfilling(&token) {
            let batch = std::time::Instant::now();
            let step = storage.write_attachment_facts().unwrap();
            batches.push((batch.elapsed(), step.documents));
        }
        let total = total.elapsed();
        let mut times = batches.iter().map(|(time, _)| *time).collect::<Vec<_>>();
        times.sort();
        let percentile = |p: usize| times[(times.len() - 1) * p / 100];
        let documents: u64 = batches.iter().map(|(_, documents)| documents).sum();
        println!(
            "documents={documents} batches={} open={open:?} total={total:?} p50={:?} p95={:?} max={:?}",
            batches.len(),
            percentile(50),
            percentile(95),
            times.last().unwrap()
        );
        let mut engine = Engine::new(storage);
        let stored = document(&engine, project(1_000_000)).await;
        assert_eq!(date_facts(&stored).len(), 3);
        assert!(fenced(&mut engine, 8).await.is_empty());
    });
    std::fs::remove_dir_all(&directory).unwrap();
}

fn date_sort(offset_minutes: i32) -> crate::property_sort::PropertySort {
    serde_json::from_value(json!({
        "kind": "date", "definitionId": id(3), "offsetMinutes": offset_minutes
    }))
    .unwrap()
}

/// How a host answers a date-sorted first page: compiled, fenced, then read.
async fn date_sorted<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    direction: &str,
    offset_minutes: i32,
) -> Option<Vec<RecordKey>> {
    let mut filter = filters(None);
    filter["projectFilter"] = json!({"literal": {"owner": VIEWER}});
    let sort = date_sort(offset_minutes);
    let crate::SoupFilterCompileOutcome::Supported(query) =
        crate::property_sort::compile_current_property_sort_request(
            engine.storage(),
            filter,
            direction,
            100,
            &sort,
        )
        .unwrap()
    else {
        return None;
    };
    let fence = crate::property_sort::property_sort_fence_query(&query, &sort)
        .unwrap()
        .expect("a date sort is fenced");
    let fenced = engine
        .reconcile_predicate_index(&fence, &[])
        .await
        .unwrap()
        .value;
    if !crate::property_sort::property_sort_fence_clear(&fenced) {
        return None;
    }
    match engine.query_predicate_index(&query).await.unwrap().value {
        PredicateQueryResult::Complete(keys) => Some(keys),
        other => panic!("{other:?}"),
    }
}

/// A date sort orders whole days at midnight in the viewer's offset among
/// timed values, then rows without a value by latest update, as the server
/// does; and the cache answers it only once every matching document has
/// current date facts.
#[test]
fn date_sort_orders_whole_days_in_the_viewer_offset_and_waits_for_current_facts() {
    pollster::block_on(async {
        let database = cache_turso::TursoMemoryDatabase::new("property-date-sort.db");
        let mut engine = Engine::new(database.open("property-date-sort").unwrap());
        let items = page(vec![
            // A whole day: midnight in the viewer's zone.
            (
                100,
                vec![date(3, 3001, date_value("2026-11-18T00:00:00Z", false))],
            ),
            (
                101,
                vec![date(3, 3002, date_value("2026-11-18T03:00:00Z", true))],
            ),
            (102, vec![date(3, 3003, Value::Null)]),
            (103, vec![]),
            (
                104,
                vec![date(3, 3004, date_value("2026-11-17T23:00:00Z", true))],
            ),
        ]);
        write(&mut engine, DATES, &Map::new(), &items, VIEWER).await;
        let keys = |numbers: &[u128]| numbers.iter().map(|n| project(*n)).collect::<Vec<_>>();
        // Five hours west of UTC the whole day starts at 05:00Z.
        assert_eq!(
            date_sorted(&mut engine, "ASC", -300).await,
            Some(keys(&[104, 101, 100, 103, 102]))
        );
        assert_eq!(
            date_sorted(&mut engine, "DESC", -300).await,
            Some(keys(&[100, 101, 104, 103, 102]))
        );
        // At UTC it starts at 00:00Z, before the 03:00Z value.
        assert_eq!(
            date_sorted(&mut engine, "ASC", 0).await,
            Some(keys(&[104, 100, 101, 103, 102]))
        );

        // A server page with the same evidence reconciles to the same order.
        let minutes = |micros: i64| micros.div_euclid(60_000_000);
        let mut filter = filters(None);
        filter["projectFilter"] = json!({"literal": {"owner": VIEWER}});
        let crate::SoupFilterCompileOutcome::Supported(query) =
            crate::property_sort::compile_current_property_sort_request(
                engine.storage(),
                filter,
                "ASC",
                100,
                &date_sort(-300),
            )
            .unwrap()
        else {
            panic!("supported");
        };
        let baseline = [
            (104, Some(minutes(NOV_18 - HOUR))),
            (101, Some(minutes(NOV_18 + 3 * HOUR))),
            (100, Some(minutes(NOV_18) + 300)),
            (103, None),
            (102, None),
        ]
        .into_iter()
        .map(|(n, primary)| {
            crate::property_sort::property_sort_baseline_entry(
                project(n).as_str().to_owned(),
                primary,
                &format!("2025-01-0{}T00:00:00Z", n - 99),
                "ASC",
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
        assert_eq!(
            engine
                .reconcile_predicate_index(&query, &baseline)
                .await
                .unwrap()
                .value
                .keys,
            keys(&[104, 101, 100, 103, 102])
        );

        // A cache written before the facts: the server orders it until the
        // backfill has written them.
        let mut storage = engine.into_storage();
        cache_turso::migration_test_hooks::forget_date_facts(&mut storage).unwrap();
        storage.try_close().unwrap();
        let mut engine = Engine::new(database.open("property-date-sort").unwrap());
        assert_eq!(date_sorted(&mut engine, "ASC", -300).await, None);
        // Whatever the backfill's progress says, the fence finds them.
        let fence = crate::property_sort::property_sort_fence_query(&query, &date_sort(-300))
            .unwrap()
            .unwrap();
        let fenced = engine
            .reconcile_predicate_index(&fence, &[])
            .await
            .unwrap()
            .value;
        assert!(!crate::property_sort::property_sort_fence_clear(&fenced));
        engine
            .storage()
            .finish_backfill(&date_day_attribute(Uuid::from_u128(3)))
            .unwrap();
        assert_eq!(
            date_sorted(&mut engine, "ASC", -300).await,
            Some(keys(&[104, 101, 100, 103, 102]))
        );
    });
}
