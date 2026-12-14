use super::*;
use predicate_index::{ExactValue, IndexQuery, PartitionPredicate};

#[test]
fn sparse_conjunction_probes_candidates_instead_of_materializing_broad_facts() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("conjunction-probe-cost").unwrap();
        let token = |value| Token::new(value).unwrap();
        storage
            .put_batch_with_projections(
                Vec::new(),
                (0..2_000)
                    .map(|n| {
                        let mut document = authoritative_projection(
                            &format!("Thing:{n:05}"),
                            if n < 8 { "selected" } else { "other" },
                        );
                        document.integer_facts.push(predicate_index::IntegerFact {
                            attribute: token("number"),
                            value: n,
                        });
                        ProjectionMutation::Replace(document)
                    })
                    .collect(),
            )
            .await
            .unwrap();
        let query = ValidatedIndexQuery::new(IndexQuery {
            profile: Profile::new(token("profile-v1")),
            partitions: vec![PartitionPredicate {
                partition: token("thing"),
                predicate: PredicateExpr::And(
                    Box::new(PredicateExpr::Exact {
                        attribute: token("owner"),
                        value: ExactValue::utf8("selected").unwrap(),
                    }),
                    Box::new(PredicateExpr::And(
                        Box::new(PredicateExpr::ExactExists {
                            attribute: token("server-relation"),
                        }),
                        Box::new(PredicateExpr::And(
                            Box::new(PredicateExpr::I64Range {
                                attribute: token("number"),
                                lower: Some(RangeBound::Inclusive(0)),
                                upper: None,
                            }),
                            Box::new(PredicateExpr::Not(Box::new(PredicateExpr::Exact {
                                attribute: token("owner"),
                                value: ExactValue::utf8("excluded").unwrap(),
                            }))),
                        )),
                    )),
                ),
            }],
            sort_attribute: token("updated-at"),
            sort_direction: SortDirection::Asc,
            tie_break_direction: SortDirection::Asc,
            limit: 100,
        })
        .unwrap();
        let (sql, parameters) = compile_predicate_selection(&query, &[], true);
        let mut statement = driver::prepare(&storage.connection(), &sql).unwrap();
        let actual = driver::query_prepared(&mut statement, parameters)
            .unwrap()
            .iter()
            .map(|row| required_text(row, 0).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            (0..8).map(|n| format!("Thing:{n:05}")).collect::<Vec<_>>()
        );
        let steps = statement.metrics().vm_steps;
        assert!(
            steps < 5_000,
            "eight candidates required {steps} VM steps; residual facts must be point probes"
        );
    });
}

/// Receipt pages hydrate a bounded set of IDs inside a selected inbox. Extra
/// cached threads must not widen that lookup or materialize the whole inbox.
#[test]
fn bounded_id_page_with_inbox_scope_stays_bounded_as_the_cache_grows() {
    block_on(async {
        let token = |value| Token::new(value).unwrap();
        let exact = |attribute: &'static str, value: &str| PredicateExpr::Exact {
            attribute: token(attribute),
            value: ExactValue::utf8(value).unwrap(),
        };
        for count in [1_000, 2_000] {
            let mut storage = TursoStorage::open_in_memory("receipt-page-cost").unwrap();
            storage
                .put_batch_with_projections(
                    Vec::new(),
                    (0..count)
                        .map(|n| {
                            let mut document =
                                authoritative_projection(&format!("Thing:{n:05}"), "inbox");
                            document.exact_facts.push(predicate_index::ExactFact {
                                attribute: token("id"),
                                value: ExactValue::utf8(&n.to_string()).unwrap(),
                            });
                            ProjectionMutation::Replace(document)
                        })
                        .collect(),
                )
                .await
                .unwrap();
            let ids = (0..50)
                .map(|n| exact("id", &n.to_string()))
                .reduce(|left, right| PredicateExpr::Or(Box::new(left), Box::new(right)))
                .unwrap();
            let query = ValidatedIndexQuery::new(IndexQuery {
                profile: Profile::new(token("profile-v1")),
                partitions: vec![PartitionPredicate {
                    partition: token("thing"),
                    predicate: PredicateExpr::And(Box::new(ids), Box::new(exact("owner", "inbox"))),
                }],
                sort_attribute: token("updated-at"),
                sort_direction: SortDirection::Desc,
                tie_break_direction: SortDirection::Desc,
                limit: 100,
            })
            .unwrap();
            let (sql, parameters) = compile_predicate_selection(&query, &[], true);
            let plan = driver::query(
                &storage.connection(),
                &format!("EXPLAIN QUERY PLAN {}", sql.as_str()),
                parameters.clone(),
            )
            .unwrap();
            let details = plan
                .iter()
                .map(|row| required_text(row, 3).unwrap())
                .collect::<Vec<_>>();
            assert!(
                details
                    .iter()
                    .any(|detail| detail.contains("exact_facts_lookup_idx")),
                "{details:?}"
            );
            let started = std::time::Instant::now();
            let mut statement = driver::prepare(&storage.connection(), &sql).unwrap();
            let rows = driver::query_prepared(&mut statement, parameters).unwrap();
            let elapsed = started.elapsed();
            assert_eq!(
                rows.iter()
                    .map(|row| required_text(row, 0).unwrap())
                    .collect::<Vec<_>>(),
                (0..50)
                    .rev()
                    .map(|n| format!("Thing:{n:05}"))
                    .collect::<Vec<_>>()
            );
            let steps = statement.metrics().vm_steps;
            eprintln!(
                "receipt-page: cached={count}, ids=50, returned={}, steps={steps}, first_result_us={}, plan={details:?}",
                rows.len(),
                elapsed.as_micros()
            );
            assert!(
                steps < 20_000,
                "fifty IDs touched unrelated threads: {steps} VM steps"
            );
        }
    });
}
