//! Property sorts that read the task sort index return what the reference
//! evaluator and the set-based plan do, for authority and optimistic facts,
//! and say how they were answered.

use cache_core::{
    engine::Engine,
    predicate::{PredicateIndexStorage, PredicateQueryResult, ProjectionMutation},
    store::Storage,
    value::{EntityKey, Record},
};
use cache_turso::TursoStorage;
use item_filter_index::{
    properties::{
        DUE_DATE, PRIORITY, START_DATE, STATUS, date_day_attribute, date_facts_marker,
        date_instant_attribute, date_sort_index, document_date_facts_marker, option_sort_index,
        row_attribute, select_attribute,
    },
    vocabulary,
};
use predicate_index::{
    ExactAttributePatch, ExactFact, ExactValue, IndexDocument, IndexQuery, IntegerFact,
    OptimisticProjectionMutation, PartitionPredicate, PredicateExpr, RecordKey, SortDirection,
    SortKey, SortKeyPrimary, SortRank, ValidatedIndexQuery, evaluate_reference,
};
use proptest::prelude::*;
use uuid::Uuid;

use super::begin_optimistic_projection;

const MINUTE: i64 = 60_000_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// The facts one generated task carries.
#[derive(Debug, Clone)]
struct Facts {
    task: bool,
    owner: bool,
    due_instant: Option<i64>,
    due_day: Option<i64>,
    start_day: Option<i64>,
    updated: Option<i64>,
    statuses: Vec<u8>,
    priority: Option<u8>,
}

fn option(index: u8) -> Uuid {
    Uuid::from_u128(0xaaaa_0000 + u128::from(index))
}

fn facts() -> impl Strategy<Value = Facts> {
    // Few distinct values so keys tie often; instants within a day of
    // midnights both sides of 1970, and whole days a 14-hour offset moves
    // past their neighbours.
    let instant = prop_oneof![
        2 => Just(None),
        3 => (-3_i64..4, -15_i64..16, 0_i64..2).prop_map(|(day, hour, minute)| Some(
            day * DAY + hour * HOUR + minute * MINUTE
        )),
    ];
    let day = || prop_oneof![Just(None), (-3_i64..4).prop_map(|day| Some(day * DAY))];
    // Every projected Soup document has an update time; one without is
    // `a_task_without_an_update_time_keeps_option_sorts_set_based`.
    let updated =
        (0_i64..4, 0_i64..1_500_000).prop_map(|(second, micros)| Some(second * 1_000_000 + micros));
    (
        prop_oneof![1 => Just(false), 9 => Just(true)],
        any::<bool>(),
        instant,
        day(),
        day(),
        updated,
        proptest::collection::vec(0_u8..6, 0..3),
        proptest::option::of(0_u8..3),
    )
        .prop_map(
            |(task, owner, due_instant, due_day, start_day, updated, statuses, priority)| Facts {
                task,
                owner,
                due_instant,
                due_day,
                start_day,
                updated,
                statuses,
                priority,
            },
        )
}

fn uuid_value(id: Uuid) -> ExactValue {
    ExactValue::new(id.as_bytes().to_vec()).unwrap()
}

/// A task as the Soup projection writes it, with current date facts.
fn document(index: usize, facts: &Facts) -> IndexDocument {
    let mut exact_facts = vec![
        ExactFact {
            attribute: vocabulary::document_sub_type(),
            value: ExactValue::utf8(if facts.task { "task" } else { "document" }).unwrap(),
        },
        ExactFact {
            attribute: vocabulary::owner(),
            value: ExactValue::utf8(if facts.owner { "owner-1" } else { "owner-2" }).unwrap(),
        },
        document_date_facts_marker(),
    ];
    let mut sort_facts = Vec::new();
    let mut date = |definition: Uuid, instant: Option<i64>, day: Option<i64>| {
        if instant.is_none() && day.is_none() {
            return;
        }
        exact_facts.push(ExactFact {
            attribute: row_attribute(definition),
            value: ExactValue::utf8(format!("GraphqlEntityProperty:{definition}-{index}")).unwrap(),
        });
        exact_facts.push(date_facts_marker(definition));
        if let Some(instant) = instant {
            sort_facts.push(IntegerFact {
                attribute: date_instant_attribute(definition),
                value: instant,
            });
        }
        if let Some(day) = day {
            sort_facts.push(IntegerFact {
                attribute: date_day_attribute(definition),
                value: day,
            });
        }
    };
    date(DUE_DATE, facts.due_instant, facts.due_day);
    date(START_DATE, None, facts.start_day);
    for status in &facts.statuses {
        exact_facts.push(ExactFact {
            attribute: select_attribute(STATUS),
            value: uuid_value(option(*status)),
        });
    }
    if let Some(priority) = facts.priority {
        exact_facts.push(ExactFact {
            attribute: select_attribute(PRIORITY),
            value: uuid_value(option(10 + priority)),
        });
    }
    if let Some(updated) = facts.updated {
        sort_facts.push(IntegerFact {
            attribute: vocabulary::updated_at(),
            value: updated,
        });
    }
    let mut document = IndexDocument {
        record_key: RecordKey::new(format!("GraphqlSoupDocument:{index:04}")).unwrap(),
        profile: vocabulary::profile_v6(),
        partition: vocabulary::document_partition(),
        exact_facts,
        integer_facts: vec![],
        sort_facts,
    };
    document.canonicalize();
    document
}

/// Each indexed sort, with and without its index.
fn sort_keys() -> Vec<SortKey> {
    let ranks = |values: &[(u8, i64)]| {
        values
            .iter()
            .map(|(value, rank)| (option(*value), *rank))
            .collect::<Vec<_>>()
    };
    let mut keys = Vec::new();
    for direction in [SortDirection::Asc, SortDirection::Desc] {
        for (definition, offsets) in [
            (DUE_DATE, &[-840, 0, 330, 840][..]),
            (START_DATE, &[-840, 600][..]),
        ] {
            for offset in offsets {
                keys.push(SortKey {
                    primary: SortKeyPrimary::Date {
                        instant: date_instant_attribute(definition),
                        whole_day: date_day_attribute(definition),
                        whole_day_offset_minutes: *offset,
                    },
                    direction,
                    secondary: vocabulary::updated_at(),
                    index: date_sort_index(definition, direction),
                });
            }
        }
        // Option 5 has no rank, as a deleted option has none; 2 and 3 share
        // one. The second map reorders the same stored options, as a rank
        // change between write and read does.
        for (definition, values) in [
            (STATUS, ranks(&[(0, 2), (1, 0), (2, 1), (3, 1), (4, 7)])),
            (STATUS, ranks(&[(4, 0), (0, 1), (3, 2)])),
            (STATUS, ranks(&[])),
            (PRIORITY, ranks(&[(10, 0), (11, 1), (12, 2)])),
        ] {
            let option_ids = values.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            keys.push(SortKey {
                primary: SortKeyPrimary::Rank {
                    attribute: select_attribute(definition),
                    ranks: values
                        .iter()
                        .map(|(id, rank)| SortRank {
                            value: uuid_value(*id),
                            rank: *rank,
                        })
                        .collect(),
                },
                direction,
                secondary: vocabulary::updated_at(),
                index: option_sort_index(definition, &option_ids),
            });
        }
    }
    keys
}

fn query(sort_key: SortKey, owner_only: bool, task_only: bool, limit: u16) -> ValidatedIndexQuery {
    let task = PredicateExpr::Exact {
        attribute: vocabulary::document_sub_type(),
        value: ExactValue::utf8("task").unwrap(),
    };
    let predicate = match (owner_only, task_only) {
        (true, true) => PredicateExpr::And(
            Box::new(task),
            Box::new(PredicateExpr::Exact {
                attribute: vocabulary::owner(),
                value: ExactValue::utf8("owner-1").unwrap(),
            }),
        ),
        (false, true) => task,
        (true, false) => PredicateExpr::Exact {
            attribute: vocabulary::owner(),
            value: ExactValue::utf8("owner-1").unwrap(),
        },
        (false, false) => PredicateExpr::All,
    };
    ValidatedIndexQuery::new(IndexQuery {
        profile: vocabulary::profile_v6(),
        partitions: vec![PartitionPredicate {
            partition: vocabulary::document_partition(),
            predicate,
        }],
        sort_attribute: vocabulary::updated_at(),
        sort_direction: SortDirection::Asc,
        tie_break_direction: SortDirection::Desc,
        limit,
        sort_key: Some(sort_key),
    })
    .unwrap()
}

fn without_index(query: &ValidatedIndexQuery) -> ValidatedIndexQuery {
    let mut query = query.as_query().clone();
    if let Some(sort_key) = &mut query.sort_key {
        sort_key.index = None;
    }
    ValidatedIndexQuery::new(query).unwrap()
}

fn expected(query: &ValidatedIndexQuery, documents: &[IndexDocument]) -> Vec<RecordKey> {
    evaluate_reference(query, documents)
        .into_iter()
        .map(|hit| hit.record_key)
        .collect()
}

async fn store(storage: &mut TursoStorage, documents: &[IndexDocument]) {
    let entries = documents
        .iter()
        .map(|document| {
            let (typename, id) = document.record_key.as_str().split_once(':').unwrap();
            (EntityKey::entity(typename, &[id]), Record::default())
        })
        .collect();
    storage
        .put_batch_with_projections(
            entries,
            documents
                .iter()
                .cloned()
                .map(ProjectionMutation::Replace)
                .collect(),
        )
        .await
        .unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_sort_index_orders_as_the_reference_and_the_set_based_plan(
        all_facts in proptest::collection::vec(facts(), 0..160),
        owner_only in any::<bool>(),
        limit in prop_oneof![Just(1_u16), Just(5_u16), Just(40_u16), Just(500_u16)],
    ) {
        let documents = all_facts
            .iter()
            .enumerate()
            .map(|(index, facts)| document(index, facts))
            .collect::<Vec<_>>();
        pollster::block_on(async {
            let mut storage = TursoStorage::open_in_memory("sort-index-reference").unwrap();
            store(&mut storage, &documents).await;
            for sort_key in sort_keys() {
                let query = query(sort_key, owner_only, true, limit);
                let reference = PredicateQueryResult::Complete(expected(&query, &documents));
                let indexed = storage.query_predicate_index(&query).await.unwrap();
                let plan = storage.take_sort_plan();
                assert_eq!(indexed, reference, "{:?} via {plan:?}", query.as_query().sort_key);
                assert!(
                    matches!(
                        plan,
                        Some(
                            "window"
                                | "fallback:margin"
                                | "fallback:cap"
                                | "fallback:sparse"
                                | "fallback:null-band"
                        )
                    ),
                    "{plan:?}"
                );
                let set_based = storage.query_predicate_index(&without_index(&query)).await.unwrap();
                assert_eq!(storage.take_sort_plan(), Some("set-based"));
                assert_eq!(set_based, reference);
            }
        });
    }
}

/// A query that does not require tasks searches documents the index does
/// not cover, so the set-based plan answers it, and still in order.
#[test]
fn a_query_beyond_tasks_takes_the_set_based_plan() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-scope").unwrap();
        let facts = |task, due| Facts {
            task,
            owner: true,
            due_instant: due,
            due_day: None,
            start_day: None,
            updated: Some(1),
            statuses: vec![],
            priority: None,
        };
        let documents = vec![
            document(0, &facts(true, Some(DAY))),
            document(1, &facts(false, Some(0))),
        ];
        store(&mut storage, &documents).await;
        let sort_key = sort_keys().remove(0);
        let query = query(sort_key, true, false, 10);
        assert_eq!(
            storage.query_predicate_index(&query).await.unwrap(),
            PredicateQueryResult::Complete(expected(&query, &documents))
        );
        assert_eq!(storage.take_sort_plan(), Some("fallback:scope"));
    });
}

/// Whole days at the page's end that the offset could move into it make the
/// window read on; past the cap they fall back with the margin as reason.
#[test]
fn whole_days_past_the_cap_fall_back_for_the_margin() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-margin").unwrap();
        // 5,000 timed tasks a minute apart on day 0, then a whole day 1 that
        // a -14 h offset sorts before most of them.
        let mut documents = (0..5_000)
            .map(|index| {
                document(
                    index,
                    &Facts {
                        task: true,
                        owner: true,
                        due_instant: Some(DAY / 2 + i64::try_from(index).unwrap() * MINUTE / 8),
                        due_day: None,
                        start_day: None,
                        updated: Some(1),
                        statuses: vec![],
                        priority: None,
                    },
                )
            })
            .collect::<Vec<_>>();
        documents.push(document(
            5_000,
            &Facts {
                task: true,
                owner: true,
                due_instant: None,
                due_day: Some(DAY),
                start_day: None,
                updated: Some(1),
                statuses: vec![],
                priority: None,
            },
        ));
        store(&mut storage, &documents).await;
        let date_key = |offset| SortKey {
            primary: SortKeyPrimary::Date {
                instant: date_instant_attribute(DUE_DATE),
                whole_day: date_day_attribute(DUE_DATE),
                whole_day_offset_minutes: offset,
            },
            direction: SortDirection::Asc,
            secondary: vocabulary::updated_at(),
            index: date_sort_index(DUE_DATE, SortDirection::Asc),
        };
        for (offset, plan) in [(0, "window"), (840, "fallback:margin")] {
            let query = query(date_key(offset), false, true, 100);
            assert_eq!(
                storage.query_predicate_index(&query).await.unwrap(),
                PredicateQueryResult::Complete(expected(&query, &documents)),
                "offset {offset}"
            );
            assert_eq!(storage.take_sort_plan(), Some(plan), "offset {offset}");
        }
    });
}

/// Shadows carry index facts their composition derives: a patched due date
/// and status move the task, a created task joins, and the stale authority
/// facts of the patched one are not read.
#[test]
fn optimistic_tasks_order_by_their_index_facts() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-optimistic").unwrap();
        let facts = |due, updated, statuses: &[u8]| Facts {
            task: true,
            owner: true,
            due_instant: due,
            due_day: None,
            start_day: None,
            updated,
            statuses: statuses.to_vec(),
            priority: None,
        };
        let documents = vec![
            document(0, &facts(Some(3 * DAY), Some(1_000_000), &[1])),
            document(1, &facts(Some(DAY), Some(2_000_000), &[0])),
            document(2, &facts(None, Some(3_000_000), &[])),
        ];
        store(&mut storage, &documents).await;
        let mut engine = Engine::new(storage);
        let created = document(3, &facts(None, Some(4_000_000), &[2]));
        begin_optimistic_projection(
            &mut engine,
            vec![
                OptimisticProjectionMutation::Patch {
                    record_key: documents[0].record_key.clone(),
                    profile: vocabulary::profile_v6(),
                    partition: vocabulary::document_partition(),
                    exact: vec![ExactAttributePatch {
                        attribute: select_attribute(STATUS),
                        values: vec![uuid_value(option(2))],
                    }],
                    integers: vec![],
                    sorts: vec![IntegerFact {
                        attribute: date_instant_attribute(DUE_DATE),
                        value: 0,
                    }],
                },
                OptimisticProjectionMutation::Replace(created.clone()),
            ],
        )
        .await;
        let mut patched = documents[0].clone();
        patched
            .exact_facts
            .retain(|fact| fact.attribute != select_attribute(STATUS));
        patched.exact_facts.push(ExactFact {
            attribute: select_attribute(STATUS),
            value: uuid_value(option(2)),
        });
        patched
            .sort_facts
            .retain(|fact| fact.attribute != date_instant_attribute(DUE_DATE));
        patched.sort_facts.push(IntegerFact {
            attribute: date_instant_attribute(DUE_DATE),
            value: 0,
        });
        patched.canonicalize();
        let effective = vec![patched, documents[1].clone(), documents[2].clone(), created];
        for sort_key in sort_keys() {
            for limit in [1, 2, 500] {
                let query = query(sort_key.clone(), false, true, limit);
                let order = expected(&query, &effective);
                assert_eq!(
                    engine.query_predicate_index(&query).await.unwrap(),
                    PredicateQueryResult::Optimistic(order),
                    "{:?}",
                    query.as_query().sort_key
                );
                assert_eq!(engine.storage().take_sort_plan(), Some("window"));
            }
        }
    });
}

/// A task whose date facts are not known current holds no date index facts,
/// and storage reports the index not ready for that date until it is.
#[test]
fn an_unproven_task_keeps_the_date_index_unready() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-unproven").unwrap();
        let facts = Facts {
            task: true,
            owner: true,
            due_instant: Some(DAY),
            due_day: None,
            start_day: None,
            updated: Some(1),
            statuses: vec![],
            priority: None,
        };
        store(&mut storage, &[document(0, &facts)]).await;
        assert!(storage.sort_index_ready(DUE_DATE).unwrap());
        let mut unproven = document(1, &facts);
        unproven
            .exact_facts
            .retain(|fact| *fact != date_facts_marker(DUE_DATE));
        store(&mut storage, &[unproven]).await;
        assert!(!storage.sort_index_ready(DUE_DATE).unwrap());
        assert!(storage.sort_index_ready(START_DATE).unwrap());
    });
}

/// The walk of tasks without a ranked option reads update times, so a task
/// without one keeps option sorts on the set-based plan, still in order.
#[test]
fn a_task_without_an_update_time_keeps_option_sorts_set_based() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-no-update").unwrap();
        let facts = |updated| Facts {
            task: true,
            owner: true,
            due_instant: None,
            due_day: None,
            start_day: None,
            updated,
            statuses: vec![],
            priority: None,
        };
        let documents = vec![document(0, &facts(Some(1))), document(1, &facts(None))];
        store(&mut storage, &documents).await;
        for sort_key in sort_keys() {
            let option = matches!(sort_key.primary, SortKeyPrimary::Rank { .. });
            let query = query(sort_key, false, true, 10);
            assert_eq!(
                storage.query_predicate_index(&query).await.unwrap(),
                PredicateQueryResult::Complete(expected(&query, &documents))
            );
            assert_eq!(
                storage.take_sort_plan(),
                Some(if option {
                    "fallback:unproven"
                } else {
                    "window"
                })
            );
        }
    });
}

/// Other partitions a query searches hold no index facts: their rows read
/// the key per match and merge with the walked tasks.
#[test]
fn other_partitions_merge_with_the_walked_tasks() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-index-partitions").unwrap();
        let facts = |due: Option<i64>, updated| Facts {
            task: true,
            owner: true,
            due_instant: due,
            due_day: None,
            start_day: None,
            updated: Some(updated),
            statuses: vec![1],
            priority: None,
        };
        let mut documents = (0..300)
            .map(|index| document(index, &facts(Some(i64::try_from(index).unwrap() * HOUR), 5)))
            .collect::<Vec<_>>();
        // A project with a due date before every task's, and one without.
        for (index, due) in [(300, Some(-DAY)), (301, None)] {
            let mut project = document(index, &facts(due, 9));
            project.partition = vocabulary::project_partition();
            project.record_key = RecordKey::new(format!("GraphqlSoupProject:{index:04}")).unwrap();
            documents.push(project);
        }
        store(&mut storage, &documents).await;
        for sort_key in sort_keys() {
            for limit in [1, 50, 500] {
                let mut query = query(sort_key.clone(), true, true, limit)
                    .as_query()
                    .clone();
                query.partitions.push(PartitionPredicate {
                    partition: vocabulary::project_partition(),
                    predicate: PredicateExpr::Exact {
                        attribute: vocabulary::owner(),
                        value: ExactValue::utf8("owner-1").unwrap(),
                    },
                });
                let query = ValidatedIndexQuery::new(query).unwrap();
                assert_eq!(
                    storage.query_predicate_index(&query).await.unwrap(),
                    PredicateQueryResult::Complete(expected(&query, &documents)),
                    "{:?} {limit}",
                    query.as_query().sort_key
                );
                assert_eq!(storage.take_sort_plan(), Some("window"));
            }
        }
    });
}
