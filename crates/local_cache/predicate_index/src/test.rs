use chrono::{TimeZone, Timelike};

use super::*;

fn token(value: &str) -> Token {
    Token::new(value).unwrap()
}

fn exact(value: &str) -> ExactValue {
    ExactValue::utf8(value).unwrap()
}

fn document(key: &str, owner: &str, updated_at: i64) -> IndexDocument {
    IndexDocument {
        record_key: RecordKey::new(key).unwrap(),
        profile: Profile::new(token("soup-flat-v1")),
        partition: token("document"),
        exact_facts: vec![ExactFact {
            attribute: token("owner"),
            value: exact(owner),
        }],
        integer_facts: vec![IntegerFact {
            attribute: token("updated-at"),
            value: updated_at,
        }],
        sort_facts: vec![IntegerFact {
            attribute: token("updated-at"),
            value: updated_at,
        }],
    }
}

#[test]
fn simplifies_without_distributing_boolean_expressions() {
    let leaf = PredicateExpr::Exact {
        attribute: token("owner"),
        value: exact("user-1"),
    };
    let expression = PredicateExpr::And(
        Box::new(PredicateExpr::All),
        Box::new(PredicateExpr::Or(
            Box::new(PredicateExpr::None),
            Box::new(PredicateExpr::Not(Box::new(PredicateExpr::Not(Box::new(
                leaf.clone(),
            ))))),
        )),
    );

    assert_eq!(expression.validate_and_simplify().unwrap(), leaf);
}

#[test]
fn validates_all_four_range_boundaries() {
    let attribute = token("updated-at");
    let document = document("Document:1", "user-1", 10);
    for (lower, upper, expected) in [
        (
            Some(RangeBound::Inclusive(10)),
            Some(RangeBound::Inclusive(10)),
            true,
        ),
        (
            Some(RangeBound::Exclusive(10)),
            Some(RangeBound::Inclusive(11)),
            false,
        ),
        (
            Some(RangeBound::Inclusive(9)),
            Some(RangeBound::Exclusive(10)),
            false,
        ),
        (
            Some(RangeBound::Exclusive(9)),
            Some(RangeBound::Exclusive(11)),
            true,
        ),
    ] {
        let expression = PredicateExpr::I64Range {
            attribute: attribute.clone(),
            lower,
            upper,
        }
        .validate_and_simplify()
        .unwrap();
        assert_eq!(document.matches(&expression), expected);
    }
}

#[test]
fn missing_fact_is_false_and_not_uses_partition_document_universe() {
    let document = document("Document:1", "user-1", 10);
    let missing = PredicateExpr::Exact {
        attribute: token("project-id"),
        value: exact("project-1"),
    };

    assert!(!document.matches(&missing));
    assert!(document.matches(&PredicateExpr::Not(Box::new(missing))));
}

#[test]
fn reference_evaluator_orders_with_stable_tie_breaker_and_limit() {
    let query = ValidatedIndexQuery::new(IndexQuery {
        profile: Profile::new(token("soup-flat-v1")),
        partitions: vec![PartitionPredicate {
            partition: token("document"),
            predicate: PredicateExpr::Exact {
                attribute: token("owner"),
                value: exact("user-1"),
            },
        }],
        sort_attribute: token("updated-at"),
        sort_direction: SortDirection::Desc,
        tie_break_direction: SortDirection::Desc,
        limit: 2,
        sort_key: None,
    })
    .unwrap();
    let documents = vec![
        document("Document:1", "user-1", 10),
        document("Document:3", "user-1", 10),
        document("Document:2", "user-1", 20),
        document("Document:4", "user-2", 30),
    ];

    assert_eq!(
        evaluate_reference(&query, &documents)
            .into_iter()
            .map(|hit| hit.record_key.as_str().to_owned())
            .collect::<Vec<_>>(),
        vec!["Document:2", "Document:3"]
    );
}

#[test]
fn preserves_sub_millisecond_timestamp_precision() {
    let timestamp = Utc
        .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
        .unwrap()
        .with_nanosecond(123_456_000)
        .unwrap();

    assert_eq!(utc_timestamp_micros(timestamp) % 1_000_000, 123_456);
}

#[test]
fn deserialization_cannot_bypass_validation() {
    assert!(serde_json::from_str::<Token>(r#""not a token""#).is_err());
    assert!(
        serde_json::from_value::<ValidatedIndexQuery>(serde_json::json!({
            "profile": "soup-flat-v1",
            "partitions": [{ "partition": "document", "predicate": "All" }],
            "sort_attribute": "updated-at",
            "sort_direction": "Asc",
            "tie_break_direction": "Asc",
            "limit": 0
        }))
        .is_err()
    );

    let partition = token("document");
    let profile = Profile::new(token("soup-flat-v1"));
    let query = ValidatedIndexQuery::new(IndexQuery {
        profile: profile.clone(),
        partitions: vec![PartitionPredicate {
            partition: partition.clone(),
            predicate: PredicateExpr::Exact {
                attribute: token("owner"),
                value: exact("user-1"),
            },
        }],
        sort_attribute: token("updated-at"),
        sort_direction: SortDirection::Asc,
        tie_break_direction: SortDirection::Asc,
        limit: 20,
        sort_key: None,
    })
    .unwrap();
    assert!(query.includes_scope(&profile, &partition));
    assert!(!query.includes_scope(&profile, &token("project")));

    let unknown = |affected_attributes| OptimisticProjectionMutation::Unknown {
        record_key: RecordKey::new("Document:1").unwrap(),
        profile: profile.clone(),
        partition: partition.clone(),
        affected_attributes,
    };
    assert!(unknown(Vec::new()).makes_query_uncertain(&query));
    assert!(!unknown(vec![token("file-type")]).makes_query_uncertain(&query));

    let mut too_deep = PredicateExpr::All;
    for _ in 0..MAX_EXPRESSION_DEPTH {
        too_deep = PredicateExpr::Not(Box::new(too_deep));
    }
    assert_eq!(
        too_deep.validate_and_simplify(),
        Err(ValidationError::ExpressionDepth)
    );
}

#[test]
fn rejects_empty_ranges_duplicate_partitions_and_duplicate_sort_facts() {
    assert_eq!(
        PredicateExpr::I64Range {
            attribute: token("updated-at"),
            lower: Some(RangeBound::Exclusive(10)),
            upper: Some(RangeBound::Inclusive(10)),
        }
        .validate_and_simplify(),
        Err(ValidationError::InvalidRange)
    );

    let query = IndexQuery {
        profile: Profile::new(token("soup-flat-v1")),
        partitions: vec![
            PartitionPredicate {
                partition: token("document"),
                predicate: PredicateExpr::All,
            },
            PartitionPredicate {
                partition: token("document"),
                predicate: PredicateExpr::All,
            },
        ],
        sort_attribute: token("updated-at"),
        sort_direction: SortDirection::Asc,
        tie_break_direction: SortDirection::Asc,
        limit: 20,
        sort_key: None,
    };
    assert_eq!(
        ValidatedIndexQuery::new(query),
        Err(ValidationError::DuplicatePartition)
    );

    let mut document = document("Document:1", "user-1", 10);
    document.sort_facts.push(IntegerFact {
        attribute: token("updated-at"),
        value: 11,
    });
    assert_eq!(document.validate(), Err(ValidationError::DuplicateSortFact));

    // Past sixteen sort facts the duplicate check takes its other path.
    document.sort_facts.pop();
    document.sort_facts.extend((0..20).map(|index| IntegerFact {
        attribute: token(&format!("sort-{index}")),
        value: index,
    }));
    assert_eq!(document.validate(), Ok(()));
    document.sort_facts.push(IntegerFact {
        attribute: token("sort-3"),
        value: 0,
    });
    assert_eq!(document.validate(), Err(ValidationError::DuplicateSortFact));
}

#[test]
fn set_cardinality_does_not_consume_the_attribute_budget() {
    let mut doc = document("Document:1", "user-1", 10);
    doc.exact_facts.extend((0..10_000).map(|i| ExactFact {
        attribute: token("members"),
        value: exact(&i.to_string()),
    }));
    doc.integer_facts
        .extend((0..10_000).map(|value| IntegerFact {
            attribute: token("numbers"),
            value,
        }));
    doc.validate().unwrap();

    let patch = OptimisticProjectionMutation::PatchExact {
        record_key: doc.record_key.clone(),
        profile: doc.profile.clone(),
        partition: doc.partition.clone(),
        remove: doc.exact_facts.clone(),
        insert: doc.exact_facts.clone(),
    };
    patch.validate().unwrap();
    assert!(matches!(
        ExactValue::new(vec![0; MAX_EXACT_VALUE_BYTES + 1]),
        Err(ValidationError::ExactValueTooLarge(_))
    ));
}

#[test]
fn document_and_patch_attribute_budgets_include_every_fact_family() {
    let mut doc = document("Document:1", "user-1", 10);
    doc.exact_facts = (0..MAX_ATTRIBUTES_PER_DOCUMENT - 1)
        .map(|i| ExactFact {
            attribute: token(&format!("attribute-{i}")),
            value: exact("value"),
        })
        .collect();
    // updated-at is shared by integer and sort facts: one attribute name.
    doc.validate().unwrap();
    doc.integer_facts.push(IntegerFact {
        attribute: token("extra"),
        value: 1,
    });
    assert_eq!(doc.validate(), Err(ValidationError::DocumentAttributes));

    let patch = OptimisticProjectionMutation::Patch {
        record_key: doc.record_key.clone(),
        profile: doc.profile.clone(),
        partition: doc.partition.clone(),
        exact: doc
            .exact_facts
            .iter()
            .map(|fact| ExactAttributePatch {
                attribute: fact.attribute.clone(),
                values: vec![fact.value.clone()],
            })
            .collect(),
        integers: doc
            .integer_facts
            .iter()
            .map(|fact| IntegerAttributePatch {
                attribute: fact.attribute.clone(),
                values: vec![fact.value],
            })
            .collect(),
        sorts: doc.sort_facts.clone(),
    };
    assert_eq!(patch.validate(), Err(ValidationError::DocumentAttributes));

    let patch = OptimisticProjectionMutation::PatchExact {
        record_key: doc.record_key,
        profile: doc.profile,
        partition: doc.partition,
        remove: doc.exact_facts,
        insert: vec![
            ExactFact {
                attribute: token("updated-at"),
                value: exact("one"),
            },
            ExactFact {
                attribute: token("extra"),
                value: exact("two"),
            },
        ],
    };
    assert_eq!(patch.validate(), Err(ValidationError::DocumentAttributes));
}

#[test]
fn uncertainty_can_clear_exact_fields_after_a_wildcard() {
    let owner = token("owner");
    let updated_at = token("updated-at");
    let mut uncertainty = OptimisticUncertainty::default();

    uncertainty.mark(&[]);
    assert!(uncertainty.affects(&owner));
    assert!(uncertainty.affects(&updated_at));

    uncertainty.clear([owner.clone()]);
    assert!(!uncertainty.affects(&owner));
    assert!(uncertainty.affects(&updated_at));

    uncertainty.mark(std::slice::from_ref(&owner));
    assert!(uncertainty.affects(&owner));
    uncertainty.clear([owner.clone(), updated_at]);
    assert!(!uncertainty.affects(&owner));
}

#[test]
fn canonical_documents_are_deterministic_and_deduplicate_membership_facts() {
    let mut document = document("Document:1", "user-1", 10);
    document.exact_facts.push(document.exact_facts[0].clone());
    document
        .integer_facts
        .push(document.integer_facts[0].clone());
    document.exact_facts.push(ExactFact {
        attribute: token("file-type"),
        value: exact("pdf"),
    });
    document.exact_facts.reverse();

    document.canonicalize();

    assert_eq!(document.exact_facts.len(), 2);
    assert_eq!(document.integer_facts.len(), 1);
    assert!(document.validate().is_ok());
    assert_eq!(document.exact_facts, {
        let mut expected = document.exact_facts.clone();
        expected.sort();
        expected
    });
}

#[test]
fn effective_projection_rejects_an_unassigned_owner() {
    let projection = EffectiveOptimisticProjection {
        owner: 0,
        state: OptimisticProjectionState::Complete(document("Document:1", "user-1", 10)),
        uncertainty: OptimisticUncertainty::default(),
    };
    assert_eq!(
        projection.validate(),
        Err(ValidationError::InvalidOptimisticOwner)
    );
}

#[test]
fn sort_fact_derivation_copies_the_source_only_when_every_required_fact_matches() {
    const RULE: SortFactDerivation = SortFactDerivation {
        profiles: &["profile-v1", "profile-v1b"],
        source: "source-ts",
        target: "target-ts",
        required: &[("visible", &[1]), ("kind", b"a")],
    };
    let base = IndexDocument {
        record_key: RecordKey::new("Thing:1").unwrap(),
        profile: Profile::new(token("profile-v1")),
        partition: token("thing"),
        exact_facts: vec![
            ExactFact {
                attribute: token("visible"),
                value: ExactValue::new([1]).unwrap(),
            },
            ExactFact {
                attribute: token("kind"),
                value: exact("a"),
            },
        ],
        integer_facts: vec![],
        sort_facts: vec![IntegerFact {
            attribute: token("source-ts"),
            value: 7,
        }],
    };
    assert_eq!(
        RULE.derive(&base),
        Some(IntegerFact {
            attribute: token("target-ts"),
            value: 7
        })
    );
    let mut other_profile = base.clone();
    other_profile.profile = Profile::new(token("profile-v2"));
    assert_eq!(RULE.derive(&other_profile), None);
    let mut second_profile = base.clone();
    second_profile.profile = Profile::new(token("profile-v1b"));
    assert_eq!(RULE.derive(&second_profile).map(|fact| fact.value), Some(7));
    let mut hidden = base.clone();
    hidden.exact_facts[0].value = ExactValue::new([0]).unwrap();
    assert_eq!(RULE.derive(&hidden), None);
    let mut missing = base.clone();
    missing.exact_facts.pop();
    assert_eq!(RULE.derive(&missing), None);
    let mut no_source = base;
    no_source.sort_facts.clear();
    assert_eq!(RULE.derive(&no_source), None);
    assert_eq!(
        RULE.fingerprint(),
        "profile-v1|profile-v1b:source-ts->target-ts[visible=01,kind=61]"
    );

    // Applying replaces a stale copy, removes one the facts no longer
    // derive, and leaves other profiles alone.
    let stale = IntegerFact {
        attribute: token("target-ts"),
        value: 3,
    };
    let mut applied = base_with(&hidden_free(), Some(stale.clone()));
    RULE.apply(&mut applied);
    assert_eq!(
        applied.sort_facts,
        vec![
            IntegerFact {
                attribute: token("source-ts"),
                value: 7
            },
            IntegerFact {
                attribute: token("target-ts"),
                value: 7
            },
        ]
    );
    let mut now_hidden = base_with(&hidden_free(), Some(stale.clone()));
    now_hidden.exact_facts[0].value = ExactValue::new([0]).unwrap();
    RULE.apply(&mut now_hidden);
    assert_eq!(now_hidden.sort_facts.len(), 1);
    let mut foreign = base_with(&hidden_free(), Some(stale.clone()));
    foreign.profile = Profile::new(token("profile-v2"));
    RULE.apply(&mut foreign);
    assert!(foreign.sort_facts.contains(&stale));

    fn hidden_free() -> Vec<ExactFact> {
        vec![
            ExactFact {
                attribute: token("visible"),
                value: ExactValue::new([1]).unwrap(),
            },
            ExactFact {
                attribute: token("kind"),
                value: exact("a"),
            },
        ]
    }
    fn base_with(exact_facts: &[ExactFact], target: Option<IntegerFact>) -> IndexDocument {
        IndexDocument {
            record_key: RecordKey::new("Thing:1").unwrap(),
            profile: Profile::new(token("profile-v1")),
            partition: token("thing"),
            exact_facts: exact_facts.to_vec(),
            integer_facts: vec![],
            sort_facts: std::iter::once(IntegerFact {
                attribute: token("source-ts"),
                value: 7,
            })
            .chain(target)
            .collect(),
        }
    }
}

#[test]
fn derived_sort_facts_are_as_uncertain_as_their_inputs() {
    const RULE: SortFactDerivation = SortFactDerivation {
        profiles: &["profile-v1"],
        source: "source-ts",
        target: "target-ts",
        required: &[("visible", &[1])],
    };
    let profile = Profile::new(token("profile-v1"));
    let target = token("target-ts");

    // A copy of an uncertain source, or of a document whose required fact
    // is uncertain, is uncertain.
    for input in ["source-ts", "visible"] {
        let mut uncertainty = OptimisticUncertainty::default();
        uncertainty.mark(&[token(input)]);
        RULE.apply_uncertainty(&profile, &mut uncertainty);
        assert!(uncertainty.affects(&target), "{input}");
    }
    // Certain inputs make the copy certain, even when everything else is not.
    let mut uncertainty = OptimisticUncertainty::default();
    uncertainty.mark(&[target.clone()]);
    RULE.apply_uncertainty(&profile, &mut uncertainty);
    assert!(!uncertainty.affects(&target));
    let mut all = OptimisticUncertainty::default();
    all.mark(&[]);
    all.clear([token("source-ts"), token("visible")]);
    RULE.apply_uncertainty(&profile, &mut all);
    assert!(!all.affects(&target));
    assert!(all.affects(&token("other")));
    let mut all_but_source = OptimisticUncertainty::default();
    all_but_source.mark(&[]);
    all_but_source.clear([token("source-ts"), target.clone()]);
    RULE.apply_uncertainty(&profile, &mut all_but_source);
    assert!(all_but_source.affects(&target));
    // Other profiles are left alone.
    let mut foreign = OptimisticUncertainty::default();
    foreign.mark(&[token("source-ts")]);
    RULE.apply_uncertainty(&Profile::new(token("profile-v2")), &mut foreign);
    assert!(!foreign.affects(&target));
}

fn date_key(direction: SortDirection, offset: i32) -> SortKey {
    SortKey {
        primary: SortKeyPrimary::Date {
            instant: token("due-instant"),
            whole_day: token("due-day"),
            whole_day_offset_minutes: offset,
        },
        direction,
        secondary: token("updated-at"),
        index: None,
    }
}

fn sort_key_query(sort_key: SortKey, sort_direction: SortDirection) -> IndexQuery {
    IndexQuery {
        profile: Profile::new(token("soup-flat-v1")),
        partitions: vec![PartitionPredicate {
            partition: token("document"),
            predicate: PredicateExpr::All,
        }],
        sort_attribute: token("updated-at"),
        sort_direction,
        tie_break_direction: SortDirection::Desc,
        limit: 10,
        sort_key: Some(sort_key),
    }
}

#[test]
fn sort_key_puts_missing_keys_last_in_both_directions_then_latest_first() {
    const MINUTE: i64 = 60_000_000;
    for direction in [SortDirection::Asc, SortDirection::Desc] {
        let early = pack_sort_key(Some(10), direction, Some(5_000_000));
        let late = pack_sort_key(Some(20), direction, Some(5_000_000));
        let missing = pack_sort_key(None, direction, Some(9_000_000));
        assert_eq!(early < late, direction == SortDirection::Asc);
        assert!(early.max(late) < missing);
        // Equal keys: the later secondary first, a missing one last.
        let newer = pack_sort_key(Some(10), direction, Some(6_000_000));
        assert!(newer < early);
        assert!(early < pack_sort_key(Some(10), direction, None));
        // Out-of-range keys clamp instead of overflowing into another key.
        assert!(pack_sort_key(Some(i64::MAX), direction, Some(0)) < missing);
    }

    // A whole day reads as midnight in the viewer's zone: 330 minutes east of
    // UTC, a day's midnight is 05:30 the previous day in UTC.
    let key = date_key(SortDirection::Asc, 330);
    let mut day = document("GraphqlSoupDocument:1", "owner", 0);
    day.sort_facts.push(IntegerFact {
        attribute: token("due-day"),
        value: 0,
    });
    let mut timed = document("GraphqlSoupDocument:2", "owner", 0);
    timed.sort_facts.push(IntegerFact {
        attribute: token("due-instant"),
        value: -331 * MINUTE,
    });
    assert_eq!(key.primary(&day), Some(-330));
    assert!(key.value(&timed) < key.value(&day));
    // A timed value wins over a whole day on the same document.
    timed.sort_facts.push(IntegerFact {
        attribute: token("due-day"),
        value: 0,
    });
    assert_eq!(key.primary(&timed), Some(-331));
}

#[test]
fn sort_key_rank_is_the_lowest_known_option() {
    let key = SortKey {
        primary: SortKeyPrimary::Rank {
            attribute: token("status"),
            ranks: vec![
                SortRank {
                    value: ExactValue::byte(1),
                    rank: 4,
                },
                SortRank {
                    value: ExactValue::byte(2),
                    rank: 3,
                },
            ],
        },
        direction: SortDirection::Asc,
        secondary: token("updated-at"),
        index: None,
    };
    let mut document = document("GraphqlSoupDocument:1", "owner", 0);
    assert_eq!(key.primary(&document), None);
    for value in [1, 2, 9] {
        document.exact_facts.push(ExactFact {
            attribute: token("status"),
            value: ExactValue::byte(value),
        });
    }
    assert_eq!(key.primary(&document), Some(3));
}

#[test]
fn sort_key_queries_validate_bounds_and_refuse_a_keyset() {
    assert!(
        ValidatedIndexQuery::new(sort_key_query(
            date_key(SortDirection::Desc, 0),
            SortDirection::Asc
        ))
        .is_ok()
    );
    assert_eq!(
        ValidatedIndexQuery::new(sort_key_query(
            date_key(SortDirection::Asc, 0),
            SortDirection::Desc
        )),
        Err(ValidationError::SortKey)
    );
    assert_eq!(
        ValidatedIndexQuery::new(sort_key_query(
            date_key(SortDirection::Asc, MAX_SORT_KEY_OFFSET_MINUTES + 1),
            SortDirection::Asc
        )),
        Err(ValidationError::SortKey)
    );
    let duplicate = SortKey {
        primary: SortKeyPrimary::Rank {
            attribute: token("status"),
            ranks: vec![
                SortRank {
                    value: ExactValue::byte(1),
                    rank: 0,
                },
                SortRank {
                    value: ExactValue::byte(1),
                    rank: 1,
                },
            ],
        },
        direction: SortDirection::Asc,
        secondary: token("updated-at"),
        index: None,
    };
    assert_eq!(
        ValidatedIndexQuery::new(sort_key_query(duplicate, SortDirection::Asc)),
        Err(ValidationError::SortKey)
    );

    let query = ValidatedIndexQuery::new(sort_key_query(
        date_key(SortDirection::Asc, 0),
        SortDirection::Asc,
    ))
    .unwrap();
    assert_eq!(
        query.after(0, RecordKey::new("GraphqlSoupDocument:1").unwrap()),
        Err(ValidationError::SortKeyKeyset)
    );
    // The sort key's facts are dependencies, so a change to them re-runs a
    // live query.
    assert!(query.sorts_by_attribute(&token("due-day")));
    assert!(!query.sorts_by_attribute(&token("owner")));
}

#[test]
fn reference_evaluation_keeps_documents_without_a_key() {
    let query = ValidatedIndexQuery::new(sort_key_query(
        date_key(SortDirection::Asc, 0),
        SortDirection::Asc,
    ))
    .unwrap();
    let mut dated = document("GraphqlSoupDocument:1", "owner", 1_000_000);
    dated.sort_facts.push(IntegerFact {
        attribute: token("due-instant"),
        value: 0,
    });
    let undated = document("GraphqlSoupDocument:2", "owner", 2_000_000);
    let keys = evaluate_reference(&query, &[undated, dated])
        .into_iter()
        .map(|hit| hit.record_key.as_str().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(keys, ["GraphqlSoupDocument:1", "GraphqlSoupDocument:2"]);
}
