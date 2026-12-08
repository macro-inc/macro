//! Queries ordered by a computed sort key return what the reference
//! evaluator does, for authority and optimistic facts.

use cache_core::{
    engine::Engine,
    predicate::{PredicateIndexStorage, PredicateQueryResult, ProjectionMutation},
    store::Storage,
    value::{EntityKey, Record},
};
use cache_turso::TursoStorage;
use predicate_index::{
    ExactAttributePatch, ExactFact, ExactValue, IndexDocument, IndexQuery, IntegerFact,
    OptimisticProjectionMutation, PartitionPredicate, PredicateExpr, RecordKey, SortDirection,
    SortKey, SortKeyPrimary, SortRank, ValidatedIndexQuery, evaluate_reference,
};
use proptest::prelude::*;

use super::{begin_optimistic_projection, profile, token};

const MINUTE: i64 = 60_000_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// The facts one generated document carries.
#[derive(Debug, Clone)]
struct Facts {
    owner: bool,
    instant: Option<i64>,
    whole_day: Option<i64>,
    updated: Option<i64>,
    options: Vec<u8>,
}

fn facts() -> impl Strategy<Value = Facts> {
    // Few distinct values, so keys and secondary values tie often, and
    // instants and days both before and after 1970.
    let instant = prop_oneof![
        Just(None),
        (-3_i64..4, 0_i64..3, 0_i64..2_000_000)
            .prop_map(|(day, minute, micros)| Some(day * DAY + minute * MINUTE + micros)),
    ];
    let whole_day = prop_oneof![Just(None), (-3_i64..4).prop_map(|day| Some(day * DAY))];
    let updated = prop_oneof![
        Just(None),
        (0_i64..3, 0_i64..1_500_000).prop_map(|(second, micros)| Some(second * 1_000_000 + micros)),
    ];
    (
        any::<bool>(),
        instant,
        whole_day,
        updated,
        proptest::collection::vec(0_u8..5, 0..3),
    )
        .prop_map(|(owner, instant, whole_day, updated, options)| Facts {
            owner,
            instant,
            whole_day,
            updated,
            options,
        })
}

fn document(index: usize, facts: &Facts) -> IndexDocument {
    let mut exact_facts = vec![ExactFact {
        attribute: token("owner"),
        value: ExactValue::utf8(if facts.owner { "owner-1" } else { "owner-2" }).unwrap(),
    }];
    exact_facts.extend(facts.options.iter().map(|option| ExactFact {
        attribute: token("status"),
        value: ExactValue::byte(*option),
    }));
    let sort_facts = [
        ("due-instant", facts.instant),
        ("due-day", facts.whole_day),
        ("updated-at", facts.updated),
    ]
    .into_iter()
    .filter_map(|(attribute, value)| {
        value.map(|value| IntegerFact {
            attribute: token(attribute),
            value,
        })
    })
    .collect();
    let mut document = IndexDocument {
        record_key: RecordKey::new(format!("GraphqlSoupDocument:{index:03}")).unwrap(),
        profile: profile(),
        partition: token("document"),
        exact_facts,
        integer_facts: vec![],
        sort_facts,
    };
    document.canonicalize();
    document
}

fn sort_keys() -> Vec<SortKey> {
    let ranks = |values: &[(u8, i64)]| {
        values
            .iter()
            .map(|(value, rank)| SortRank {
                value: ExactValue::byte(*value),
                rank: *rank,
            })
            .collect()
    };
    let mut keys = Vec::new();
    for direction in [SortDirection::Asc, SortDirection::Desc] {
        for offset in [-300, 0, 330] {
            keys.push(SortKey {
                primary: SortKeyPrimary::Date {
                    instant: token("due-instant"),
                    whole_day: token("due-day"),
                    whole_day_offset_minutes: offset,
                },
                direction,
                secondary: token("updated-at"),
                index: None,
            });
        }
        // Option 4 has no rank, as a deleted option has none.
        for values in [ranks(&[(0, 2), (1, 0), (2, 1), (3, 1)]), ranks(&[])] {
            keys.push(SortKey {
                primary: SortKeyPrimary::Rank {
                    attribute: token("status"),
                    ranks: values,
                },
                direction,
                secondary: token("updated-at"),
                index: None,
            });
        }
    }
    keys
}

fn query(sort_key: SortKey, owner_only: bool, limit: u16) -> ValidatedIndexQuery {
    let predicate = if owner_only {
        PredicateExpr::Exact {
            attribute: token("owner"),
            value: ExactValue::utf8("owner-1").unwrap(),
        }
    } else {
        PredicateExpr::All
    };
    ValidatedIndexQuery::new(IndexQuery {
        profile: profile(),
        partitions: vec![PartitionPredicate {
            partition: token("document"),
            predicate,
        }],
        sort_attribute: token("updated-at"),
        sort_direction: SortDirection::Asc,
        tie_break_direction: SortDirection::Desc,
        limit,
        sort_key: Some(sort_key),
    })
    .unwrap()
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
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn turso_orders_sort_keys_as_the_reference(
        all_facts in proptest::collection::vec(facts(), 0..60),
        owner_only in any::<bool>(),
        limit in prop_oneof![Just(5_u16), Just(500_u16)],
    ) {
        let documents = all_facts
            .iter()
            .enumerate()
            .map(|(index, facts)| document(index, facts))
            .collect::<Vec<_>>();
        pollster::block_on(async {
            let mut storage = TursoStorage::open_in_memory("sort-key-reference").unwrap();
            store(&mut storage, &documents).await;
            for sort_key in sort_keys() {
                let query = query(sort_key, owner_only, limit);
                assert_eq!(
                    storage.query_predicate_index(&query).await.unwrap(),
                    PredicateQueryResult::Complete(expected(&query, &documents)),
                    "{:?}",
                    query.as_query().sort_key
                );
            }
        });
    }
}

#[test]
fn optimistic_facts_order_by_the_sort_key() {
    pollster::block_on(async {
        let mut storage = TursoStorage::open_in_memory("sort-key-optimistic").unwrap();
        let facts = |instant, updated, options: &[u8]| Facts {
            owner: true,
            instant,
            whole_day: None,
            updated,
            options: options.to_vec(),
        };
        let documents = vec![
            document(0, &facts(Some(3 * DAY), Some(1_000_000), &[1])),
            document(1, &facts(Some(DAY), Some(2_000_000), &[0])),
            document(2, &facts(None, Some(3_000_000), &[])),
        ];
        store(&mut storage, &documents).await;
        let mut engine = Engine::new(storage);

        // The first document gets an earlier due date and a new status; a new
        // document with no due date is created.
        let created = document(3, &facts(None, Some(4_000_000), &[2]));
        begin_optimistic_projection(
            &mut engine,
            vec![
                OptimisticProjectionMutation::Patch {
                    record_key: documents[0].record_key.clone(),
                    profile: profile(),
                    partition: token("document"),
                    exact: vec![ExactAttributePatch {
                        attribute: token("status"),
                        values: vec![ExactValue::byte(2)],
                    }],
                    integers: vec![],
                    sorts: vec![IntegerFact {
                        attribute: token("due-instant"),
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
            .retain(|fact| fact.attribute != token("status"));
        patched.exact_facts.push(ExactFact {
            attribute: token("status"),
            value: ExactValue::byte(2),
        });
        patched
            .sort_facts
            .retain(|fact| fact.attribute != token("due-instant"));
        patched.sort_facts.push(IntegerFact {
            attribute: token("due-instant"),
            value: 0,
        });
        patched.canonicalize();
        let effective = vec![patched, documents[1].clone(), documents[2].clone(), created];
        for sort_key in sort_keys() {
            let query = query(sort_key, false, 500);
            let order = expected(&query, &effective);
            assert_eq!(order.len(), 4);
            assert_eq!(
                engine.query_predicate_index(&query).await.unwrap(),
                PredicateQueryResult::Optimistic(order),
                "{:?}",
                query.as_query().sort_key
            );
        }
    });
}
