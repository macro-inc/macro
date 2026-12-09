use super::*;
use cache_core::{
    engine::{Engine, HydrationScope},
    people::{
        AffinityProfile, ContextAction, ContextUpdate, PeopleMode, PeopleSearch,
        PeopleSearchResult, PersonFactPatch, PersonFacts,
    },
    value::CacheValue,
};
use pollster::block_on;
use uuid::Uuid;
const VIEWER: &str = "macro|viewer@example.com";
const EPOCH: Uuid = Uuid::from_u128(2);
fn key(user: &str) -> EntityKey<'static> {
    EntityKey::entity(
        "GraphqlContact",
        &[&Uuid::new_v5(
            &Uuid::new_v5(&Uuid::NAMESPACE_OID, VIEWER.as_bytes()),
            user.as_bytes(),
        )
        .to_string()],
    )
}
fn record(user: &str, name: &str) -> Record {
    Record {
        fields: [
            ("userId".into(), CacheValue::String(user.into())),
            (
                "email".into(),
                CacheValue::String(user.strip_prefix("macro|").unwrap().into()),
            ),
            ("name".into(), CacheValue::String(name.into())),
        ]
        .into(),
    }
}
async fn seed(count: usize) -> (Engine<TursoStorage>, HydrationScope) {
    let mut engine = Engine::new(TursoStorage::open_in_memory("indexed-names").unwrap());
    engine
        .write_query(
            None,
            "{ user { id } }",
            None,
            &serde_json::Map::new(),
            &serde_json::json!({"user":{"id":VIEWER}}),
            Some(VIEWER),
        )
        .await
        .unwrap();
    let scope = HydrationScope {
        identity: VIEWER.into(),
        storage_generation: engine.current_storage_generation().await.unwrap(),
        contact_fence: None,
    };
    let mut storage = engine.into_storage();
    storage
        .put_batch(vec![(key(VIEWER), record(VIEWER, "Viewer"))])
        .await
        .unwrap();
    for start in (0..count).step_by(500) {
        storage
            .put_batch(
                (start..(start + 500).min(count))
                    .map(|i| {
                        let id = format!("macro|p{i:06}@example.com");
                        (
                            key(&id),
                            record(
                                &id,
                                if i + 200 >= count {
                                    "Late person"
                                } else {
                                    "Other person"
                                },
                            ),
                        )
                    })
                    .collect(),
            )
            .await
            .unwrap();
    }
    let mut engine = Engine::new(storage);
    engine
        .update_people_context(&ContextUpdate {
            scope: scope.clone(),
            epoch: EPOCH,
            action: ContextAction::Begin {
                previous_epoch: None,
            },
        })
        .await
        .unwrap();
    engine
        .update_people_context(&ContextUpdate {
            scope: scope.clone(),
            epoch: EPOCH,
            action: ContextAction::Commit,
        })
        .await
        .unwrap();
    (engine, scope)
}
fn request(scope: &HydrationScope, query: &str, mode: PeopleMode) -> PeopleSearch {
    PeopleSearch {
        scope: scope.clone(),
        mode,
        query: query.into(),
        excluded: vec![],
        sender_domain: None,
        limit: 50,
        now_ms: 0,
        cursor: None,
        list_priority: vec![],
        only_listed: false,
        affinity_profile: None,
        match_local_part: None,
        exclude_automated: None,
    }
}
async fn reference(
    engine: &Engine<TursoStorage>,
    request: &PeopleSearch,
    epoch: Uuid,
) -> PeopleSearchResult {
    let mut read = NameSearchRead::new(request, epoch, engine.people_read_version()).unwrap();
    let storage = engine.storage();
    storage
        .visit_contact_records(&SearchQuery::new(""), |k, r| read.push(k, r, None))
        .await
        .unwrap();
    if !read.prior_dm_targets().is_empty() {
        storage
            .visit_contact_records(&SearchQuery::new(""), |k, r| read.note_prior_alias(k, r))
            .await
            .unwrap();
    }
    read.finish().unwrap()
}
async fn parity(
    engine: &mut Engine<TursoStorage>,
    request: &PeopleSearch,
    epoch: Uuid,
) -> PeopleSearchResult {
    let reference = reference(engine, request, epoch).await;
    let indexed = engine.search_people(request).await.unwrap();
    assert_eq!(
        serde_json::to_value(&indexed).unwrap(),
        serde_json::to_value(reference).unwrap(),
        "{} {:?} {:?} {:?} {:?}",
        request.query,
        request.mode,
        request.affinity_profile,
        request.match_local_part,
        request.exclude_automated
    );
    indexed
}
#[test]
fn indexed_stages_match_complete_scan_across_sparse_prefixes_overflow_and_continuations() {
    block_on(async {
        let (mut engine, scope) = seed(5000).await;
        for query in [
            "",
            "Late person",
            "late",
            "other",
            "la per",
            "per la",
            "ate",
            "missing",
            "p004999@",
            "p004999@example.com",
            "p004999",
            "example.com",
        ] {
            for mode in [
                PeopleMode::Command,
                PeopleMode::Recipient,
                PeopleMode::Mention,
                PeopleMode::Property,
            ] {
                let mut request = request(&scope, query, mode);
                request.excluded = vec!["macro|p004800@example.com".try_into().unwrap()];
                for _ in 0..3 {
                    let result = parity(&mut engine, &request, EPOCH).await;
                    let PeopleSearchResult::Page { next_cursor, .. } = result else {
                        panic!("page");
                    };
                    if next_cursor.is_none() {
                        break;
                    }
                    request.cursor = next_cursor;
                }
            }
        }
        let mut storage = engine.into_storage();
        let overflow = (0..70)
            .map(|i| format!("word{i}"))
            .collect::<Vec<_>>()
            .join(" ")
            + " zzoverflow";
        storage
            .put_batch(vec![
                (
                    key("macro|overflow@example.com"),
                    record("macro|overflow@example.com", &overflow),
                ),
                (
                    key("macro|nul@example.com"),
                    record("macro|nul@example.com", "Late\0label"),
                ),
            ])
            .await
            .unwrap();
        // A first name shares the exact tier; a comma list, a hyphenated first
        // name, a last name and a control character after the name do not.
        // People the viewer messages lead every word-start match.
        let first_names = [
            ("macro|zed@example.com", "Zed", None),
            ("macro|zed.okafor@example.com", "Zed Okafor", Some(100)),
            ("macro|zed.group@example.com", "Zed, Group", Some(400)),
            ("macro|zed.ann@example.com", "Zed-Ann Person", None),
            ("macro|okafor.zed@example.com", "Okafor Zed", Some(200)),
            ("macro|zed.control@example.com", "Zed\u{1}Person", None),
            ("macro|ozeda@example.com", "Ozeda", Some(900)),
        ];
        storage
            .put_batch(
                first_names
                    .iter()
                    .map(|(user, name, _)| (key(user), record(user, name)))
                    .collect(),
            )
            .await
            .unwrap();
        let mut engine = Engine::new(storage);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch {
                    updates: first_names
                        .iter()
                        .filter_map(|(user, _, time)| {
                            Some(PersonFactPatch {
                                user_id: (*user).try_into().unwrap(),
                                facts: PersonFacts {
                                    last_interaction_ms: Some((*time)?),
                                    ..Default::default()
                                },
                            })
                        })
                        .collect(),
                },
            })
            .await
            .unwrap();
        for query in ["zzover", "late\0", "%", "_"] {
            parity(
                &mut engine,
                &request(&scope, query, PeopleMode::Recipient),
                EPOCH,
            )
            .await;
        }
        for mode in [
            PeopleMode::Command,
            PeopleMode::Recipient,
            PeopleMode::Mention,
            PeopleMode::Property,
        ] {
            parity(&mut engine, &request(&scope, "zed okafor", mode), EPOCH).await;
            let mut request = request(&scope, "zed", mode);
            request.limit = 2;
            let mut listed = vec![];
            loop {
                let PeopleSearchResult::Page {
                    people,
                    next_cursor,
                    ..
                } = parity(&mut engine, &request, EPOCH).await
                else {
                    panic!("page");
                };
                listed.extend(
                    people
                        .into_iter()
                        .map(|person| (person.user_id.to_string(), person.match_rank)),
                );
                let Some(cursor) = next_cursor else { break };
                request.cursor = Some(cursor);
            }
            assert_eq!(
                listed
                    .iter()
                    .map(|(user, rank)| (user.as_str(), *rank))
                    .collect::<Vec<_>>(),
                [
                    ("macro|zed.okafor@example.com", 5),
                    ("macro|zed.group@example.com", 4),
                    ("macro|okafor.zed@example.com", 4),
                    ("macro|zed@example.com", 3),
                    ("macro|zed.ann@example.com", 2),
                    ("macro|zed.control@example.com", 2),
                    ("macro|ozeda@example.com", 1),
                ],
                "{mode:?}"
            );
        }
    });
}
#[test]
fn messaged_word_prefixes_page_ahead_of_unmessaged_exact_names_at_scale() {
    block_on(async {
        let (engine, scope) = seed(5000).await;
        let mut storage = engine.into_storage();
        storage
            .put_batch(
                (0..300)
                    .map(|i| {
                        let user = format!("macro|q{i:06}@example.com");
                        (key(&user), record(&user, "Person Other"))
                    })
                    .chain([(
                        key("macro|brother@example.com"),
                        record("macro|brother@example.com", "Brother Person"),
                    )])
                    .collect(),
            )
            .await
            .unwrap();
        let mut engine = Engine::new(storage);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch {
                    updates: (0..200)
                        .map(|i| (format!("macro|q{i:06}@example.com"), 1000 + i))
                        .chain([("macro|brother@example.com".to_owned(), 5000)])
                        .map(|(user, time)| PersonFactPatch {
                            user_id: user.try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: Some(time),
                                ..Default::default()
                            },
                        })
                        .collect(),
                },
            })
            .await
            .unwrap();
        for mode in [
            PeopleMode::Command,
            PeopleMode::Recipient,
            PeopleMode::Mention,
            PeopleMode::Property,
        ] {
            let mut request = request(&scope, "other", mode);
            request.limit = 120;
            let mut listed = vec![];
            for _ in 0..3 {
                let PeopleSearchResult::Page {
                    people,
                    next_cursor,
                    ..
                } = parity(&mut engine, &request, EPOCH).await
                else {
                    panic!("page");
                };
                listed.extend(people.into_iter().map(|p| (p.user_id, p.match_rank)));
                request.cursor = next_cursor;
            }
            assert_eq!(listed.len(), 360, "{mode:?}");
            assert_eq!(listed[0].0.as_ref(), "macro|q000199@example.com");
            assert!(listed[..200].iter().all(|(_, rank)| *rank == 4), "{mode:?}");
            assert_eq!(listed[200].0.as_ref(), "macro|p000000@example.com");
            assert!(listed[200..].iter().all(|(_, rank)| *rank == 3), "{mode:?}");
        }
    });
}
#[test]
fn address_terms_match_below_names_on_sparse_and_broad_reads() {
    block_on(async {
        let (engine, scope) = seed(5000).await;
        let mut storage = engine.into_storage();
        storage
            .put_batch(vec![
                (
                    key("macro|jdoe1@example.org"),
                    record("macro|jdoe1@example.org", "Jane Doe"),
                ),
                (
                    key("macro|ann@example.net"),
                    record("macro|ann@example.net", "Test name"),
                ),
                (
                    key("macro|asmith@example.net"),
                    record("macro|asmith@example.net", "Ann Smith"),
                ),
                // Mid-word name and address matches: equally recent, and the
                // address match's id sorts first, so only the tier orders them.
                (
                    key("macro|zsmith@example.net"),
                    record("macro|zsmith@example.net", "John Smith"),
                ),
                (
                    key("macro|ajohnson@example.net"),
                    record("macro|ajohnson@example.net", "Pat Lee"),
                ),
            ])
            .await
            .unwrap();
        let mut engine = Engine::new(storage);
        let users = |result: PeopleSearchResult| {
            let PeopleSearchResult::Page { people, .. } = result else {
                panic!("page");
            };
            people
                .into_iter()
                .map(|p| p.user_id.as_ref().to_owned())
                .collect::<Vec<_>>()
        };

        // A local part that differs from the name, and a domain.
        for (query, expected) in [
            ("jdoe", vec!["macro|jdoe1@example.org"]),
            ("example.org", vec!["macro|jdoe1@example.org"]),
            ("jdoe org", vec!["macro|jdoe1@example.org"]),
            (
                "ann",
                vec!["macro|asmith@example.net", "macro|ann@example.net"],
            ),
            (
                "ohn",
                vec!["macro|zsmith@example.net", "macro|ajohnson@example.net"],
            ),
        ] {
            let result = parity(
                &mut engine,
                &request(&scope, query, PeopleMode::Recipient),
                EPOCH,
            )
            .await;
            assert_eq!(users(result), expected, "{query}");
        }

        // More address matches than one probe holds read in rank order.
        let result = parity(
            &mut engine,
            &request(&scope, "example.com", PeopleMode::Recipient),
            EPOCH,
        )
        .await;
        let people = users(result);
        assert_eq!(people.len(), 50);
        assert!(people.iter().all(|user| user.ends_with("@example.com")));
    });
}
#[test]
fn current_epoch_overrides_inboxes_and_dm_aliases_do_not_weaken_membership() {
    block_on(async {
        let (mut engine, scope) = seed(5000).await;
        let dm = Uuid::from_u128(9);
        let mut updates = vec![];
        for i in 0..10 {
            updates.push(PersonFactPatch {
                user_id: format!("macro|p{i:06}@example.com").try_into().unwrap(),
                facts: PersonFacts {
                    last_interaction_ms: Some(100 - i),
                    secondary_inbox: i == 3,
                    direct_message: (i < 2).then_some(cache_core::people::DirectMessageFacts {
                        id: dm,
                        name: "Shared DM".into(),
                        timestamp_ms: 200,
                    }),
                    macro_frecency_ms: None,
                    email_frecency_ms: None,
                },
            });
        }
        updates.push(PersonFactPatch {
            user_id: "macro|stub@example.com".try_into().unwrap(),
            facts: PersonFacts {
                last_interaction_ms: Some(1000),
                ..Default::default()
            },
        });
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch { updates },
            })
            .await
            .unwrap();
        for mode in [
            PeopleMode::Command,
            PeopleMode::Recipient,
            PeopleMode::Property,
        ] {
            let mut req = request(&scope, "other", mode);
            req.limit = 1;
            for _ in 0..10 {
                let result = parity(&mut engine, &req, EPOCH).await;
                let PeopleSearchResult::Page {
                    people,
                    next_cursor,
                    ..
                } = result
                else {
                    panic!("page");
                };
                assert!(
                    !people
                        .iter()
                        .any(|p| p.user_id.as_ref() == "macro|stub@example.com")
                );
                if next_cursor.is_none() {
                    break;
                }
                req.cursor = next_cursor;
            }
        }
        let next = Uuid::from_u128(3);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: next,
                action: ContextAction::Begin {
                    previous_epoch: Some(EPOCH),
                },
            })
            .await
            .unwrap();
        assert!(matches!(
            engine
                .search_people(&request(&scope, "late", PeopleMode::Recipient))
                .await
                .unwrap(),
            PeopleSearchResult::ContextPending
        ));
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: next,
                action: ContextAction::Commit,
            })
            .await
            .unwrap();
        parity(
            &mut engine,
            &request(&scope, "other", PeopleMode::Recipient),
            next,
        )
        .await;
        let mut foreign = request(&scope, "", PeopleMode::Recipient);
        foreign.scope.identity = "macro|foreign@example.com".into();
        assert!(engine.search_people(&foreign).await.is_err());
    });
}
#[test]
#[ignore = "100k indexed name-policy execution"]
fn indexed_name_search_100k() {
    block_on(async {
        let (mut engine, scope) = seed(100_000).await;
        for query in [
            "Other person",
            "other",
            "person other",
            "ther",
            "Late",
            "missing",
            "example.com",
            "p099999",
            "",
        ] {
            let request = request(&scope, query, PeopleMode::Recipient);
            let start = std::time::Instant::now();
            let result = engine.search_people(&request).await.unwrap();
            let elapsed = start.elapsed();
            let expected = reference(&engine, &request, EPOCH).await;
            assert_eq!(
                serde_json::to_value(&result).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            eprintln!("indexed names {query:?}: {elapsed:?}");
        }
    });
}

#[test]
fn name_candidates_use_covering_range_and_exact_record_seeks() {
    block_on(async {
        let (engine, scope) = seed(3).await;
        let request = request(&scope, "la per", PeopleMode::Recipient);
        let read = NameSearchRead::new(&request, EPOCH, engine.people_read_version()).unwrap();
        let seed = sql::seeds(&read, NameStage::WordPrefix).remove(0);
        let (sql, params) = sql::candidate(&read, Some(NameStage::WordPrefix), &seed, true);
        let rows = driver::query(
            &engine.storage().connection(),
            &format!("EXPLAIN QUERY PLAN {sql}"),
            params,
        )
        .unwrap();
        let plan = rows
            .iter()
            .map(|row| required_text(row, 3).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            plan.contains("exact_facts_lookup_idx (attribute=? AND value>=? AND value<?)"),
            "{plan}"
        );
        assert!(
            plan.contains("records_contacts_cover_idx (__typename=? AND id=?)"),
            "{plan}"
        );
        assert!(!plan.contains("TEMP B-TREE"), "{plan}");
        let exact = super::test::request(&scope, "zed", PeopleMode::Mention);
        let read = NameSearchRead::new(&exact, EPOCH, engine.people_read_version()).unwrap();
        let seed = sql::seeds(&read, NameStage::ExactName).remove(0);
        let (sql, params) = sql::candidate(&read, Some(NameStage::ExactName), &seed, false);
        let rows = driver::query(
            &engine.storage().connection(),
            &format!("EXPLAIN QUERY PLAN {sql}"),
            params,
        )
        .unwrap();
        let plan = rows
            .iter()
            .map(|row| required_text(row, 3).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            plan.contains("exact_facts_lookup_idx (attribute=? AND value>=? AND value<?)"),
            "{plan}"
        );
    });
}

#[test]
fn stale_projection_refuses_instead_of_reporting_empty_membership() {
    block_on(async {
        let (mut engine, scope) = seed(3).await;
        let connection = engine.storage().connection();
        driver::execute(
            &connection,
            "UPDATE meta SET value='obsolete' WHERE key=?",
            vec![text(people_sql::VERSION_KEY)],
        )
        .unwrap();
        assert!(
            engine
                .search_people(&request(&scope, "", PeopleMode::Recipient))
                .await
                .is_err()
        );
    });
}

#[test]
fn ordered_early_stop_releases_statement_and_still_checks_cleanup() {
    let storage = TursoStorage::open_in_memory("early-stop").unwrap();
    let c = storage.connection();
    let sql = "SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3";
    let mut count = 0;
    driver::query_until(&c, sql, vec![], |_| {
        count += 1;
        Ok(false)
    })
    .unwrap();
    assert_eq!(count, 1);
    assert_eq!(driver::query(&c, sql, vec![]).unwrap().len(), 3);
    driver::arm_reset_failure(sql);
    assert!(driver::query_until(&c, sql, vec![], |_| Ok(false)).is_err());
}
fn listed_record(user: &str, name: &str, lists: &[&str]) -> Record {
    let mut record = record(user, name);
    record.fields.insert(
        "lists".into(),
        CacheValue::List(
            lists
                .iter()
                .map(|list| CacheValue::String((*list).into()))
                .collect(),
        ),
    );
    record
}
#[test]
fn list_groups_match_complete_scan_with_small_groups_and_continuations() {
    block_on(async {
        let (engine, scope) = seed(5000).await;
        let mut storage = engine.into_storage();
        // Five teammates and a few hundred people in each other list among
        // 5000 contacts, so a group is far smaller than one rank budget.
        let lists = |i: usize| -> &'static [&'static str] {
            match i {
                0..5 => &["teammates"],
                5..300 => &["interacted"],
                300..900 => &["gmail"],
                900 => &["gmail", "teammates"],
                901 => &["custom:1"],
                902..910 => &["invited", "outlook"],
                4900.. => &["gmail"],
                _ => &[],
            }
        };
        storage
            .put_batch(
                (0..5000)
                    .filter(|i| !lists(*i).is_empty())
                    .map(|i| {
                        let user = format!("macro|p{i:06}@example.com");
                        let name = if i + 200 >= 5000 {
                            "Late person"
                        } else {
                            "Other person"
                        };
                        (key(&user), listed_record(&user, name, lists(i)))
                    })
                    .collect(),
            )
            .await
            .unwrap();
        let mut engine = Engine::new(storage);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch {
                    updates: [2, 100, 101, 400, 905, 1000, 4950]
                        .into_iter()
                        .map(|i| PersonFactPatch {
                            user_id: format!("macro|p{i:06}@example.com").try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: Some(1000 + i64::from(i)),
                                ..Default::default()
                            },
                        })
                        .collect(),
                },
            })
            .await
            .unwrap();
        let mention = vec![
            vec!["teammates".to_owned()],
            vec!["interacted".to_owned(), "invited".to_owned()],
            vec!["gmail".to_owned(), "outlook".to_owned()],
        ];
        for (priority, only_listed) in [
            (mention.clone(), false),
            (mention.clone(), true),
            (vec![vec!["gmail".to_owned()]], false),
            (
                vec![vec!["teammates".to_owned(), "teammates".to_owned()]],
                true,
            ),
        ] {
            for query in ["", "other", "late", "person", "p000003", "missing"] {
                for mode in [
                    PeopleMode::Command,
                    PeopleMode::Recipient,
                    PeopleMode::Mention,
                    PeopleMode::Property,
                ] {
                    let mut request = request(&scope, query, mode);
                    request.list_priority = priority.clone();
                    request.only_listed = only_listed;
                    for _ in 0..3 {
                        let PeopleSearchResult::Page { next_cursor, .. } =
                            parity(&mut engine, &request, EPOCH).await
                        else {
                            panic!("page");
                        };
                        if next_cursor.is_none() {
                            break;
                        }
                        request.cursor = next_cursor;
                    }
                }
            }
        }

        // Empty browsing lists every teammate, most recent first, then the
        // next group; pages never repeat or skip anyone.
        let mut request = request(&scope, "", PeopleMode::Mention);
        request.list_priority = mention;
        request.limit = 500;
        let mut listed = vec![];
        loop {
            let PeopleSearchResult::Page {
                people,
                next_cursor,
                ..
            } = parity(&mut engine, &request, EPOCH).await
            else {
                panic!("page");
            };
            listed.extend(people.into_iter().map(|p| p.user_id.to_string()));
            let Some(cursor) = next_cursor else { break };
            request.cursor = Some(cursor);
        }
        assert_eq!(
            listed[..7],
            [
                "macro|p000002@example.com",
                "macro|p000000@example.com",
                "macro|p000001@example.com",
                "macro|p000003@example.com",
                "macro|p000004@example.com",
                "macro|p000900@example.com",
                "macro|p000905@example.com",
            ]
        );
        assert_eq!(listed.len(), 5001);
        assert_eq!(
            listed
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            5001
        );
    });
}
/// Pages a search to its end through the indexed reader, checking each page
/// against the complete scan.
async fn page_all(
    engine: &mut Engine<TursoStorage>,
    mut request: PeopleSearch,
) -> Vec<(String, u8)> {
    let mut listed = vec![];
    loop {
        let PeopleSearchResult::Page {
            people,
            next_cursor,
            ..
        } = parity(engine, &request, EPOCH).await
        else {
            panic!("page");
        };
        listed.extend(
            people
                .into_iter()
                .map(|p| (p.user_id.to_string(), p.match_rank)),
        );
        let Some(cursor) = next_cursor else {
            return listed;
        };
        request.cursor = Some(cursor);
    }
}
#[test]
fn list_group_leads_exact_over_word_prefix_on_broad_and_sparse_reads() {
    use std::ops::Range;
    block_on(async {
        let (engine, scope) = seed(5000).await;
        let mut storage = engine.into_storage();
        // "other" is an exact first name for the 4800 "Other person" contacts
        // and a word prefix of 300 "Person Other" ones, both far past a probe.
        let p = |i: usize| format!("macro|p{i:06}@example.com");
        let q = |i: usize| format!("macro|q{i:06}@example.com");
        let mut rows = (0..400)
            .map(|i| {
                let lists: &[&str] = if i < 100 { &["gmail"] } else { &["interacted"] };
                (key(&p(i)), listed_record(&p(i), "Other person", lists))
            })
            .chain((0..300).map(|i| {
                let lists: &[&str] = if i < 150 { &["teammates"] } else { &[] };
                (key(&q(i)), listed_record(&q(i), "Person Other", lists))
            }))
            .collect::<Vec<_>>();
        // Sparse: a handful of "sam" names, and one contains-only and one
        // address-only teammate for each query.
        for (user, name, lists) in [
            ("macro|brother@example.com", "Brother", &["teammates"][..]),
            ("macro|other.zed@example.com", "Zed", &["teammates"][..]),
            ("macro|sam@example.com", "Sam", &["gmail"][..]),
            ("macro|sam.b@example.com", "Sam", &["gmail"][..]),
            ("macro|nobody@example.com", "Sam", &[][..]),
            (
                "macro|samantha@example.com",
                "Samantha Mate",
                &["teammates"][..],
            ),
            ("macro|sammy@example.com", "Sammy Mail", &["outlook"][..]),
            ("macro|isam@example.com", "Isam", &["teammates"][..]),
            ("macro|desk.sam@example.com", "Desk", &["teammates"][..]),
        ] {
            rows.push((key(user), listed_record(user, name, lists)));
        }
        storage.put_batch(rows).await.unwrap();
        let mut engine = Engine::new(storage);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch {
                    updates: [(q(10), 3000), (p(200), 2000), (p(4000), 9000)]
                        .into_iter()
                        .chain([("macro|sam.b@example.com".to_owned(), 500)])
                        .map(|(user, time)| PersonFactPatch {
                            user_id: user.try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: Some(time),
                                ..Default::default()
                            },
                        })
                        .collect(),
                },
            })
            .await
            .unwrap();
        let mention = vec![
            vec!["teammates".to_owned()],
            vec!["interacted".to_owned(), "invited".to_owned()],
            vec!["gmail".to_owned(), "outlook".to_owned()],
        ];

        // Page sizes that put a boundary inside a group, at a group's last
        // person, and between exact and word-prefix matches.
        for limit in [500, 150, 149] {
            let mut request = request(&scope, "other", PeopleMode::Mention);
            request.list_priority = mention.clone();
            request.limit = limit;
            let listed = page_all(&mut engine, request).await;
            assert_eq!(listed.len(), 5102, "{limit}");
            assert_eq!(
                listed
                    .iter()
                    .map(|(id, _)| id)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                5102,
                "{limit}"
            );
            // Every person in `range` has `rank` and an id `prefix` + a number in `ids`.
            let within =
                |range: Range<usize>, rank: u8, prefix: &str, ids: Range<usize>| {
                    let id = |id: &str| -> Option<usize> {
                        id.strip_prefix(prefix)?
                            .strip_suffix("@example.com")?
                            .parse()
                            .ok()
                    };
                    assert!(
                        listed[range.clone()].iter().all(|(person, r)| *r == rank
                            && id(person).is_some_and(|n| ids.contains(&n))),
                        "{limit} {range:?}"
                    );
                };
            // Teammates whose name only starts with the query lead every
            // exact name in a later group, most recent first.
            assert_eq!(listed[0].0, q(10));
            within(0..150, 2, "macro|q", 0..150);
            assert_eq!(listed[150].0, p(200));
            within(150..450, 3, "macro|p", 100..400);
            within(450..550, 3, "macro|p", 0..100);
            assert_eq!(listed[550].0, p(4000));
            within(550..4950, 3, "macro|p", 400..4800);
            within(4950..5100, 2, "macro|q", 150..300);
            // A contains-only teammate never precedes a word-start match, nor
            // an address-only teammate a contains-only one.
            assert_eq!(listed[5100], ("macro|brother@example.com".to_owned(), 1));
            assert_eq!(listed[5101], ("macro|other.zed@example.com".to_owned(), 0));
        }

        // Without a list order the name stage leads, messaged first.
        let mut unordered = request(&scope, "other", PeopleMode::Mention);
        unordered.limit = 500;
        let listed = page_all(&mut engine, unordered).await;
        assert_eq!(listed.len(), 5102);
        assert_eq!(
            listed[..4],
            [(p(4000), 5), (p(200), 5), (q(10), 4), (p(0), 3),]
        );

        // Sparse posting sets take the probe path, one person per page.
        let mut request = request(&scope, "sam", PeopleMode::Mention);
        request.list_priority = mention;
        request.limit = 1;
        assert_eq!(
            page_all(&mut engine, request.clone()).await,
            [
                ("macro|samantha@example.com".to_owned(), 2),
                ("macro|sam.b@example.com".to_owned(), 3),
                ("macro|sam@example.com".to_owned(), 3),
                ("macro|sammy@example.com".to_owned(), 2),
                ("macro|nobody@example.com".to_owned(), 3),
                ("macro|isam@example.com".to_owned(), 1),
                ("macro|desk.sam@example.com".to_owned(), 0),
            ]
        );
        request.list_priority = vec![];
        assert_eq!(
            page_all(&mut engine, request).await,
            [
                ("macro|sam.b@example.com".to_owned(), 5),
                ("macro|nobody@example.com".to_owned(), 3),
                ("macro|sam@example.com".to_owned(), 3),
                ("macro|samantha@example.com".to_owned(), 2),
                ("macro|sammy@example.com".to_owned(), 2),
                ("macro|isam@example.com".to_owned(), 1),
                ("macro|desk.sam@example.com".to_owned(), 0),
            ]
        );
    });
}

fn record_with_lists(user: &str, name: &str, lists: &[&str]) -> Record {
    let mut rec = record(user, name);
    rec.fields.insert(
        "lists".into(),
        CacheValue::List(
            lists
                .iter()
                .map(|&l| CacheValue::String(l.into()))
                .collect(),
        ),
    );
    rec
}

fn email_request(scope: &HydrationScope, query: &str, exclude_automated: bool) -> PeopleSearch {
    let mut req = request(scope, query, PeopleMode::Recipient);
    req.affinity_profile = Some(AffinityProfile::Email);
    req.match_local_part = Some(true);
    req.exclude_automated = Some(exclude_automated);
    req
}

#[test]
fn unified_indexed_parity_bands_blending_and_options_at_scale() {
    block_on(async {
        const NOW: i64 = 1_796_500_000_000;
        const DAY: i64 = 86_400 * 1_000;

        let (engine, scope) = seed(2_500).await;
        let mut storage = engine.into_storage();
        let mut extra = vec![
            (
                key("macro|sam@example.com"),
                record_with_lists("macro|sam@example.com", "River Brooks", &["gmail"]),
            ),
            (
                key("macro|sam+alt@example.com"),
                record_with_lists("macro|sam+alt@example.com", "Sam Alt", &["gmail"]),
            ),
            (
                key("macro|jdoe@example.com"),
                record_with_lists("macro|jdoe@example.com", "Jordan Doe", &["gmail"]),
            ),
            (
                key("macro|jdo@example.com"),
                record_with_lists("macro|jdo@example.com", "Jdo Stale", &["gmail"]),
            ),
            (
                key("macro|jdo.dm@example.com"),
                record_with_lists(
                    "macro|jdo.dm@example.com",
                    "Jdo Dm",
                    &["teammates", "interacted"],
                ),
            ),
            // Quiet teammate (no PersonFacts, only `teammates` list -> Band 2 floor via BAND_RANK)
            (
                key("macro|jdo.team@example.com"),
                record_with_lists(
                    "macro|jdo.team@example.com",
                    "Jdoer Teammate",
                    &["teammates"],
                ),
            ),
            // Passive contact (no PersonFacts, only `interacted` list -> Band 1 via BAND_RANK)
            (
                key("macro|jdo.passive@example.com"),
                record_with_lists(
                    "macro|jdo.passive@example.com",
                    "Jdoer Passive",
                    &["interacted"],
                ),
            ),
            // Band 0 exact-name stranger
            (
                key("macro|jdo.exact.stranger@example.com"),
                record_with_lists("macro|jdo.exact.stranger@example.com", "Jdo", &["gmail"]),
            ),
            // Band 2 active Contains-only match (must stay below Band 0 exact-name stranger)
            (
                key("macro|contains.active@example.com"),
                record_with_lists(
                    "macro|contains.active@example.com",
                    "Ajdoz Collaborator",
                    &["teammates"],
                ),
            ),
            (
                key("macro|noreply-jdo@example.com"),
                record_with_lists("macro|noreply-jdo@example.com", "Jdo Automated", &["gmail"]),
            ),
            (
                key("macro|corp@jdo-domain.example.com"),
                record_with_lists(
                    "macro|corp@jdo-domain.example.com",
                    "Domain Match",
                    &["gmail"],
                ),
            ),
        ];
        // Add 200 single-domain directory coworkers starting with "Sam" and "Jdo"
        // so both probe and ordered-scan code paths execute.
        for i in 0..200 {
            let sam_id = format!("macro|samson{i:03}@example.com");
            extra.push((
                key(&sam_id),
                record(&sam_id, &format!("Sam Colleague{i:03}")),
            ));
            let jdo_id = format!("macro|jdoepool{i:03}@example.com");
            extra.push((
                key(&jdo_id),
                record(&jdo_id, &format!("Jdo Directory{i:03}")),
            ));
        }
        storage.put_batch(extra).await.unwrap();
        let mut engine = Engine::new(storage);
        engine
            .update_people_context(&ContextUpdate {
                scope: scope.clone(),
                epoch: EPOCH,
                action: ContextAction::Patch {
                    updates: vec![
                        PersonFactPatch {
                            user_id: "macro|jdoe@example.com".try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: None,
                                direct_message: None,
                                secondary_inbox: false,
                                macro_frecency_ms: None,
                                email_frecency_ms: Some(NOW - 7 * DAY),
                            },
                        },
                        PersonFactPatch {
                            user_id: "macro|jdo@example.com".try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: None,
                                direct_message: None,
                                secondary_inbox: false,
                                macro_frecency_ms: None,
                                email_frecency_ms: Some(NOW - 540 * DAY),
                            },
                        },
                        PersonFactPatch {
                            user_id: "macro|jdo.dm@example.com".try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: Some(NOW),
                                direct_message: None,
                                secondary_inbox: false,
                                macro_frecency_ms: Some(NOW),
                                email_frecency_ms: None,
                            },
                        },
                        PersonFactPatch {
                            user_id: "macro|contains.active@example.com".try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: Some(NOW),
                                direct_message: None,
                                secondary_inbox: false,
                                macro_frecency_ms: Some(NOW),
                                email_frecency_ms: Some(NOW),
                            },
                        },
                        PersonFactPatch {
                            user_id: "macro|corp@jdo-domain.example.com".try_into().unwrap(),
                            facts: PersonFacts {
                                last_interaction_ms: None,
                                direct_message: None,
                                secondary_inbox: false,
                                macro_frecency_ms: None,
                                email_frecency_ms: Some(NOW),
                            },
                        },
                    ],
                },
            })
            .await
            .unwrap();

        // Exact local-part match without @ ("sam") surfaces sam@example.com #1
        // above 200+ Sam* directory matches, while unmoved PeopleMode::Recipient stays unchanged.
        let sam_page = parity(&mut engine, &email_request(&scope, "sam", true), EPOCH).await;
        let PeopleSearchResult::Page { people, .. } = sam_page else {
            panic!("page");
        };
        assert_eq!(people[0].user_id.as_ref(), "macro|sam@example.com");
        assert_eq!(people[0].match_rank, 4);
        assert_eq!(people[1].user_id.as_ref(), "macro|sam+alt@example.com");
        assert_eq!(people[1].match_rank, 3);

        // Pin both band edges & 4x email blending at scale:
        // 1. Active Band 2 (weekly email > daily DM > 18mo email)
        // 2. Quiet Band 2 teammate prefix (`jdo.team`) > Band 1 passive prefix (`jdo.passive`)
        //    > Band 0 exact-name stranger (`jdo.exact.stranger`)
        // 3. Band 0 exact-name stranger (`jdo.exact.stranger`) and all 200 Band 0 strong prefixes
        //    > Band 2 Contains-only (`contains.active`)!
        let jdo_page = parity(&mut engine, &email_request(&scope, "jdo", true), EPOCH).await;
        let PeopleSearchResult::Page { people, .. } = jdo_page else {
            panic!("page");
        };
        assert_eq!(people[0].user_id.as_ref(), "macro|jdoe@example.com");
        assert_eq!(people[1].user_id.as_ref(), "macro|jdo.dm@example.com");
        assert_eq!(people[2].user_id.as_ref(), "macro|jdo@example.com");
        assert_eq!(people[3].user_id.as_ref(), "macro|jdo.team@example.com");
        assert_eq!(people[4].user_id.as_ref(), "macro|jdo.passive@example.com");
        assert_eq!(
            people[5].user_id.as_ref(),
            "macro|jdo.exact.stranger@example.com"
        );
        assert!(
            !people
                .iter()
                .any(|p| p.user_id.as_ref() == "macro|noreply-jdo@example.com")
        );
        assert!(
            !people
                .iter()
                .any(|p| p.user_id.as_ref() == "macro|contains.active@example.com"),
            "Band 2 Contains-only match must rank below all 200+ Band 0 strong matches"
        );

        // Mail search (`exclude_automated = false`) surfaces automated senders while composer hides them.
        let search_page =
            parity(&mut engine, &email_request(&scope, "noreply", false), EPOCH).await;
        let PeopleSearchResult::Page {
            people: search_people,
            ..
        } = search_page
        else {
            panic!("page");
        };
        assert_eq!(
            search_people[0].user_id.as_ref(),
            "macro|noreply-jdo@example.com"
        );
        let compose_page =
            parity(&mut engine, &email_request(&scope, "noreply", true), EPOCH).await;
        let PeopleSearchResult::Page {
            people: compose_people,
            ..
        } = compose_page
        else {
            panic!("page");
        };
        assert!(compose_people.is_empty());

        // Differential pagination parity across all option combinations & query shapes.
        for profile in [
            None,
            Some(AffinityProfile::General),
            Some(AffinityProfile::Email),
            Some(AffinityProfile::Command),
        ] {
            for (match_local, exclude_auto, mode) in [
                (Some(true), Some(true), PeopleMode::Recipient),
                (Some(true), Some(false), PeopleMode::Recipient),
                (Some(false), Some(true), PeopleMode::Property),
                (None, None, PeopleMode::Command),
            ] {
                for query in [
                    "",
                    "sam",
                    "jdo",
                    "j",
                    "jordan d",
                    "jdo@",
                    "sam@example.com",
                    "noreply-jdo@example.com",
                    "ajdoz",
                    "jdo-domain",
                ] {
                    let mut req = request(&scope, query, mode);
                    req.affinity_profile = profile;
                    req.match_local_part = match_local;
                    req.exclude_automated = exclude_auto;
                    req.limit = 2;
                    for _ in 0..5 {
                        let PeopleSearchResult::Page { next_cursor, .. } =
                            parity(&mut engine, &req, EPOCH).await
                        else {
                            panic!("page");
                        };
                        if next_cursor.is_none() {
                            break;
                        }
                        req.cursor = next_cursor;
                    }
                }
            }
        }
    });
}

#[test]
fn unified_people_sql_cost_is_bounded_at_n_and_2n() {
    block_on(async {
        let mut metrics = Vec::new();
        for n in [2_000_usize, 4_000_usize] {
            let (engine, scope) = seed(n).await;
            let mut storage = engine.into_storage();
            let mut rows = vec![
                (
                    key("macro|sam@example.com"),
                    record("macro|sam@example.com", "River Brooks"),
                ),
                (
                    key("macro|jdoe@example.com"),
                    record("macro|jdoe@example.com", "Jordan Doe"),
                ),
            ];
            for i in 0..300 {
                let id = format!("macro|jcolleague{i:03}@example.com");
                let label = format!("Jordan Colleague{i:03}");
                let rec = if (60..120).contains(&i) {
                    record_with_lists(&id, &label, &["teammates"])
                } else if (120..180).contains(&i) {
                    record_with_lists(&id, &label, &["interacted"])
                } else {
                    record(&id, &label)
                };
                rows.push((key(&id), rec));
            }
            storage.put_batch(rows).await.unwrap();
            let mut engine = Engine::new(storage);
            engine
                .update_people_context(&ContextUpdate {
                    scope: scope.clone(),
                    epoch: EPOCH,
                    action: ContextAction::Patch {
                        updates: (0..60)
                            .map(|i| PersonFactPatch {
                                user_id: format!("macro|jcolleague{i:03}@example.com")
                                    .try_into()
                                    .unwrap(),
                                facts: PersonFacts {
                                    last_interaction_ms: None,
                                    direct_message: None,
                                    secondary_inbox: false,
                                    macro_frecency_ms: Some(1_794_000_000_000 + i as i64 * 1_000),
                                    email_frecency_ms: Some(1_795_000_000_000 + i as i64 * 1_000),
                                },
                            })
                            .chain([PersonFactPatch {
                                user_id: "macro|jdoe@example.com".try_into().unwrap(),
                                facts: PersonFacts {
                                    last_interaction_ms: None,
                                    direct_message: None,
                                    secondary_inbox: false,
                                    macro_frecency_ms: None,
                                    email_frecency_ms: Some(1_796_000_000_000),
                                },
                            }])
                            .collect(),
                    },
                })
                .await
                .unwrap();

            let conn = engine.storage().connection();
            // 1. ExactLocalPart seed ("sam" -> email_lower prefix "sam@")
            let sam_req = email_request(&scope, "sam", true);
            let sam_read =
                NameSearchRead::new(&sam_req, EPOCH, engine.people_read_version()).unwrap();
            let sam_seed = sql::seeds(&sam_read, NameStage::ExactLocalPart).remove(0);
            let (sam_sql, sam_params) =
                sql::candidate(&sam_read, Some(NameStage::ExactLocalPart), &sam_seed, false);
            let sam_plan = explain_plan(&conn, &sam_sql, sam_params.clone());
            assert!(
                sam_plan
                    .iter()
                    .any(|line| line.contains("exact_facts_lookup_idx")),
                "ExactLocalPart must seek exact_facts_lookup_idx: {sam_plan:?}"
            );
            let mut sam_stmt = driver::prepare(&conn, &sam_sql).unwrap();
            let sam_rows = driver::query_prepared(&mut sam_stmt, sam_params).unwrap();
            assert_eq!(sam_rows.len(), 1);
            let sam_steps = sam_stmt.metrics().vm_steps;
            assert!(
                sam_steps < 5_000,
                "ExactLocalPart at N={n} took {sam_steps} VM steps"
            );

            // 2. LocalPartPrefix seed ("jdo" -> email_lower prefix "jdo")
            let jdo_req = email_request(&scope, "jdo", true);
            let jdo_read =
                NameSearchRead::new(&jdo_req, EPOCH, engine.people_read_version()).unwrap();
            let jdo_seed = sql::seeds(&jdo_read, NameStage::LocalPartPrefix).remove(0);
            let (jdo_sql, jdo_params) = sql::candidate(
                &jdo_read,
                Some(NameStage::LocalPartPrefix),
                &jdo_seed,
                false,
            );
            let jdo_plan = explain_plan(&conn, &jdo_sql, jdo_params.clone());
            assert!(
                jdo_plan
                    .iter()
                    .any(|line| line.contains("exact_facts_lookup_idx")),
                "LocalPartPrefix must seek exact_facts_lookup_idx: {jdo_plan:?}"
            );
            let mut jdo_stmt = driver::prepare(&conn, &jdo_sql).unwrap();
            let jdo_rows = driver::query_prepared(&mut jdo_stmt, jdo_params).unwrap();
            assert_eq!(jdo_rows.len(), 1);
            let jdo_steps = jdo_stmt.metrics().vm_steps;
            assert!(
                jdo_steps < 5_000,
                "LocalPartPrefix at N={n} took {jdo_steps} VM steps"
            );

            // 3. Override ordered scans (EMAIL_RANK & RELATIONSHIP_RANK, "j" over 61 active contacts, LIMIT 51)
            let j_req = email_request(&scope, "j", true);
            let j_read = NameSearchRead::new(&j_req, EPOCH, engine.people_read_version()).unwrap();
            let mut rank_step_pair = [0_u64; 2];
            for (idx, attr_name) in [names::EMAIL_RANK, names::RELATIONSHIP_RANK]
                .into_iter()
                .enumerate()
            {
                let mut p = sql::Params::default();
                let attr = p.bind(text(attr_name));
                let epoch_prefix = EPOCH.as_bytes().to_vec();
                let low = p.bind(Value::from_blob(epoch_prefix.clone()));
                let high = p.bind(Value::from_blob(prefix_end(&epoch_prefix).unwrap()));
                let scope_sql = sql::scope(&mut p, &j_read, true);
                let filter_sql = sql::matches(&mut p, &j_read, NameStage::LocalPartPrefix);
                let rank_sql = crate::sql!(
                    "SELECT r.__typename,r.id,r.value,rank.value FROM exact_facts rank INDEXED BY exact_facts_lookup_idx CROSS JOIN index_documents d ON d.id=rank.document_id {join} WHERE rank.attribute={attr} AND rank.value>={low} AND rank.value<{high} AND {scope_sql} AND {filter_sql} ORDER BY rank.value LIMIT 51",
                    join = sql::RECORD_JOIN,
                    attr,
                    low,
                    high,
                    scope_sql,
                    filter_sql
                );
                let rank_plan = explain_plan(&conn, &rank_sql, p.values.clone());
                assert!(
                    rank_plan
                        .iter()
                        .any(|line| line.contains("exact_facts_lookup_idx")),
                    "{attr_name} ordered scan must seek exact_facts_lookup_idx: {rank_plan:?}"
                );
                assert!(
                    rank_plan
                        .iter()
                        .any(|line| line.contains("records_contacts_cover_idx")),
                    "{attr_name} ordered scan must use records_contacts_cover_idx: {rank_plan:?}"
                );
                let mut rank_stmt = driver::prepare(&conn, &rank_sql).unwrap();
                let rank_rows = driver::query_prepared(&mut rank_stmt, p.values).unwrap();
                assert_eq!(rank_rows.len(), 51);
                let rank_steps = rank_stmt.metrics().vm_steps;
                assert!(
                    rank_steps < 50_000,
                    "{attr_name} ordered scan at N={n} took {rank_steps} VM steps"
                );
                rank_step_pair[idx] = rank_steps;
            }

            // 4. Band ordered scan (BAND_RANK + NOT EXISTS people_context_epoch, "j" over 120 quiet teammates/passive contacts, LIMIT 51)
            let band_steps = {
                let mut p = sql::Params::default();
                let attr = p.bind(text(names::BAND_RANK));
                let low = p.bind(Value::from_blob(vec![]));
                let epoch_param = p.bind(Value::from_blob(EPOCH.as_bytes().to_vec()));
                let scope_sql = sql::scope(&mut p, &j_read, true);
                let filter_sql = sql::matches(&mut p, &j_read, NameStage::LocalPartPrefix);
                let band_sql = crate::sql!(
                    "SELECT r.__typename,r.id,r.value,rank.value FROM exact_facts rank INDEXED BY exact_facts_lookup_idx CROSS JOIN index_documents d ON d.id=rank.document_id {join} WHERE rank.attribute={attr} AND rank.value>={low} AND NOT EXISTS (SELECT 1 FROM exact_facts current INDEXED BY sqlite_autoindex_exact_facts_1 WHERE current.document_id=d.id AND current.attribute='{epoch}' AND current.value={epoch_param}) AND {scope_sql} AND {filter_sql} ORDER BY rank.value LIMIT 51",
                    join = sql::RECORD_JOIN,
                    attr,
                    low,
                    epoch = names::CONTEXT_EPOCH,
                    epoch_param,
                    scope_sql,
                    filter_sql
                );
                let band_plan = explain_plan(&conn, &band_sql, p.values.clone());
                for expected_idx in [
                    "exact_facts_lookup_idx",
                    "records_contacts_cover_idx",
                    "sqlite_autoindex_exact_facts_1",
                ] {
                    assert!(
                        band_plan.iter().any(|line| line.contains(expected_idx)),
                        "BAND_RANK ordered scan missing {expected_idx}: {band_plan:?}"
                    );
                }
                let mut band_stmt = driver::prepare(&conn, &band_sql).unwrap();
                let band_rows = driver::query_prepared(&mut band_stmt, p.values).unwrap();
                assert_eq!(band_rows.len(), 51);
                let steps = band_stmt.metrics().vm_steps;
                assert!(
                    steps < 50_000,
                    "BAND_RANK ordered scan at N={n} took {steps} VM steps"
                );
                steps
            };

            // 5. Default ordered scan (DEFAULT_RANK + both NOT EXISTS people_context_epoch and people_rank_band, "p" over N strangers, LIMIT 51)
            let default_steps = {
                let p_req = email_request(&scope, "p", true);
                let p_read =
                    NameSearchRead::new(&p_req, EPOCH, engine.people_read_version()).unwrap();
                let mut p = sql::Params::default();
                let attr = p.bind(text(names::DEFAULT_RANK));
                let low = p.bind(Value::from_blob(vec![]));
                let epoch_param = p.bind(Value::from_blob(EPOCH.as_bytes().to_vec()));
                let scope_sql = sql::scope(&mut p, &p_read, true);
                let filter_sql = sql::matches(&mut p, &p_read, NameStage::LocalPartPrefix);
                let default_sql = crate::sql!(
                    "SELECT r.__typename,r.id,r.value,rank.value FROM exact_facts rank INDEXED BY exact_facts_lookup_idx CROSS JOIN index_documents d ON d.id=rank.document_id {join} WHERE rank.attribute={attr} AND rank.value>={low} AND NOT EXISTS (SELECT 1 FROM exact_facts current INDEXED BY sqlite_autoindex_exact_facts_1 WHERE current.document_id=d.id AND current.attribute='{epoch}' AND current.value={epoch_param}) AND NOT EXISTS (SELECT 1 FROM exact_facts banded INDEXED BY sqlite_autoindex_exact_facts_1 WHERE banded.document_id=d.id AND banded.attribute='{band}') AND {scope_sql} AND {filter_sql} ORDER BY rank.value LIMIT 51",
                    join = sql::RECORD_JOIN,
                    attr,
                    low,
                    epoch = names::CONTEXT_EPOCH,
                    epoch_param,
                    band = names::BAND_RANK,
                    scope_sql,
                    filter_sql
                );
                let default_plan = explain_plan(&conn, &default_sql, p.values.clone());
                for expected_idx in [
                    "exact_facts_lookup_idx",
                    "records_contacts_cover_idx",
                    "sqlite_autoindex_exact_facts_1",
                ] {
                    assert!(
                        default_plan.iter().any(|line| line.contains(expected_idx)),
                        "DEFAULT_RANK ordered scan missing {expected_idx}: {default_plan:?}"
                    );
                }
                let mut default_stmt = driver::prepare(&conn, &default_sql).unwrap();
                let default_rows = driver::query_prepared(&mut default_stmt, p.values).unwrap();
                assert_eq!(default_rows.len(), 51);
                let steps = default_stmt.metrics().vm_steps;
                assert!(
                    steps < 50_000,
                    "DEFAULT_RANK ordered scan at N={n} took {steps} VM steps"
                );
                steps
            };

            metrics.push((
                n,
                sam_steps,
                jdo_steps,
                rank_step_pair[0],
                rank_step_pair[1],
                band_steps,
                default_steps,
            ));
        }
        eprintln!("CACHE_COST_METRICS: {metrics:?}");
        assert!(
            metrics[1].1 <= metrics[0].1 * 2,
            "ExactLocalPart grew >2x: {metrics:?}"
        );
        assert!(
            metrics[1].2 <= metrics[0].2 * 2,
            "LocalPartPrefix grew >2x: {metrics:?}"
        );
        assert!(
            metrics[1].3 <= metrics[0].3 * 2,
            "EMAIL_RANK grew >2x: {metrics:?}"
        );
        assert!(
            metrics[1].4 <= metrics[0].4 * 2,
            "RELATIONSHIP_RANK grew >2x: {metrics:?}"
        );
        assert!(
            metrics[1].5 <= metrics[0].5 * 2,
            "BAND_RANK grew >2x: {metrics:?}"
        );
        assert!(
            metrics[1].6 <= metrics[0].6 * 2,
            "DEFAULT_RANK grew >2x: {metrics:?}"
        );
    });
}

fn explain_plan(conn: &Db, sql: &crate::sql::Sql, params: driver::Values) -> Vec<String> {
    let explain = crate::sql!("EXPLAIN QUERY PLAN {sql}", sql);
    driver::query(conn, &explain, params)
        .unwrap()
        .into_iter()
        .map(|row| required_text(&row, 3).unwrap())
        .collect()
}
