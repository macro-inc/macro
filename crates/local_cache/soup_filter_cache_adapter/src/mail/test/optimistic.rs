use super::*;

#[test]
fn trash_snapshot_reads_complete_effective_mail_state_and_stops_at_one_batch() {
    use cache_core::record_selection::cache::RecordSelectionCache;
    pollster::block_on(async {
        let query = format!(
            "query RestoreSeed {{ user {{ id soup(input: {{initial:{{limit:200}}}}) {{ items {{ ...EmailTrashRestoreFields }} }} }} }} {}",
            trash_restore::SELECTION,
        );
        let mutation = "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id ... on GraphqlSoupEmailThread { inboxVisible mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } } } } }";
        for size in [100, 200] {
            let mut engine = Engine::new(InMemoryStorage::new());
            let mut selections = RecordSelectionCache::default();
            let generation = uuid::Uuid::from_u128(9000);
            let rows = (1..=size)
                .map(|n| {
                    let mut row = row(n);
                    row["latestNonSpamMessageTs"] = json!("2025-01-03T00:00:00Z");
                    row["latestOutboundMessageTs"] = Value::Null;
                    row
                })
                .collect::<Vec<_>>();
            write(
                &mut engine,
                &query,
                &json!({"user":{"id":VIEWER,"soup":{"items":rows}}}),
            )
            .await;
            let variables = json!({"input":{"field":"TRASHED","value":true,"threadIds":[id(12)]}})
                .as_object()
                .unwrap()
                .clone();
            let snapshot = trash_restore::capture(
                &mut engine,
                &mut selections,
                generation,
                mutation,
                Some("SetEmailThreadFolderStates"),
                &variables,
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(snapshot.generation, generation);
            assert_eq!(snapshot.records.len(), 1);
            assert_eq!(snapshot.records[0].record["inboxVisible"], true);

            // A previous local Done is part of the pre-Trash state. A later
            // snapshot must not manufacture an inbox restore from server data.
            let data = json!({"setEmailThreadFolderStates":[{"threadId":id(12),"error":null,"effect":{"__typename":TYPE,"id":id(12),"inboxVisible":false}}]});
            engine
                .begin_optimistic_write_with_projections(
                    None,
                    BeginOptimisticWrite {
                        task_dependency_recipe: None,
                        client_metadata: None,
                        uuid: "00000000-0000-7000-8000-000000009001",
                        query: mutation,
                        operation_name: Some("SetEmailThreadFolderStates"),
                        variables: &variables,
                        data: &data,
                        link_patches: &[],
                        revalidations: &[],
                        created_at_ms: 1,
                        identity_bindings: &[],
                    },
                    vec![],
                )
                .await
                .unwrap();
            let done = trash_restore::capture(
                &mut engine,
                &mut selections,
                generation,
                mutation,
                Some("SetEmailThreadFolderStates"),
                &variables,
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(done.records[0].record["inboxVisible"], false);
            assert_eq!(snapshot.records[0].record["inboxVisible"], true);

            for count in [32, 33] {
                let variables = json!({"input":{"field":"TRASHED","value":true,"threadIds":(8..8+count).map(id).collect::<Vec<_>>()}}).as_object().unwrap().clone();
                let result = trash_restore::capture(
                    &mut engine,
                    &mut selections,
                    generation,
                    mutation,
                    Some("SetEmailThreadFolderStates"),
                    &variables,
                )
                .await
                .unwrap();
                if count == 32 {
                    assert_eq!(result.unwrap().records.len(), 32);
                } else {
                    assert!(result.is_none());
                }
            }
            // An already-trashed thread has no Mail previews. Repeated Trash
            // cannot capture that empty state as an Undo prediction.
            let data = json!({"setEmailThreadFolderStates":[{"threadId":id(12),"error":null,"effect":{"__typename":TYPE,"id":id(12),"inboxVisible":false,"mailAllPreview":null,"mailDraftPreview":null,"mailSentPreview":null}}]});
            engine
                .begin_optimistic_write_with_projections(
                    None,
                    BeginOptimisticWrite {
                        task_dependency_recipe: None,
                        client_metadata: None,
                        uuid: "00000000-0000-7000-8000-000000009002",
                        query: mutation,
                        operation_name: Some("SetEmailThreadFolderStates"),
                        variables: &variables,
                        data: &data,
                        link_patches: &[],
                        revalidations: &[],
                        created_at_ms: 2,
                        identity_bindings: &[],
                    },
                    vec![],
                )
                .await
                .unwrap();
            assert!(
                trash_restore::capture(
                    &mut engine,
                    &mut selections,
                    generation,
                    mutation,
                    Some("SetEmailThreadFolderStates"),
                    &variables
                )
                .await
                .unwrap()
                .is_none()
            );
            for input in [
                json!({"field":"TRASHED","value":false,"threadIds":[id(8)]}),
                json!({"field":"INBOX","value":false,"threadIds":[id(8)]}),
                json!({"field":"TRASHED","value":true,"threadIds":["invalid"]}),
                json!({"field":"TRASHED","value":true,"threadIds":[]}),
            ] {
                let variables = json!({"input":input}).as_object().unwrap().clone();
                assert!(
                    trash_restore::capture(
                        &mut engine,
                        &mut selections,
                        generation,
                        mutation,
                        Some("SetEmailThreadFolderStates"),
                        &variables
                    )
                    .await
                    .unwrap()
                    .is_none()
                );
            }
        }
    });
}

#[test]
fn trash_snapshot_cost_with_fixed_keys_and_unrelated_pending_layers() {
    use cache_core::record_selection::cache::RecordSelectionCache;
    use std::time::Instant;

    pollster::block_on(async {
        let seed_query = format!(
            "query RestoreCostSeed {{ user {{ id soup(input: {{initial:{{limit:256}}}}) {{ items {{ ...EmailTrashRestoreFields }} }} }} }} {}",
            trash_restore::SELECTION,
        );
        let mutation = "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id ... on GraphqlSoupEmailThread { inboxVisible } } } }";
        let generation = uuid::Uuid::from_u128(9000);
        let requested = json!({"input":{"field":"TRASHED","value":true,"threadIds":(8..40).map(id).collect::<Vec<_>>()}})
            .as_object().unwrap().clone();
        for (size, pending) in [(100, 0), (200, 0), (256, 100), (256, 200)] {
            let mut engine = Engine::new(InMemoryStorage::new());
            let rows = (1..=size)
                .map(|n| {
                    let mut row = row(n);
                    row["latestNonSpamMessageTs"] = json!("2025-01-03T00:00:00Z");
                    row["latestOutboundMessageTs"] = Value::Null;
                    // Three distinct previews exercise the full selected shape.
                    row["mailAllPreview"] = json!({"id":id(n+10000)});
                    row["mailDraftPreview"] = json!({"id":id(n+20000)});
                    row["mailSentPreview"] = json!({"id":id(n+30000)});
                    row
                })
                .collect::<Vec<_>>();
            write(
                &mut engine,
                &seed_query,
                &json!({"user":{"id":VIEWER,"soup":{"items":rows}}}),
            )
            .await;
            for n in 40..40 + pending {
                let variables =
                    json!({"input":{"field":"INBOX","value":false,"threadIds":[id(n)]}})
                        .as_object()
                        .unwrap()
                        .clone();
                let data = json!({"setEmailThreadFolderStates":[{"threadId":id(n),"error":null,"effect":{"__typename":TYPE,"id":id(n),"inboxVisible":false}}]});
                engine
                    .begin_optimistic_write_with_projections(
                        None,
                        BeginOptimisticWrite {
                            task_dependency_recipe: None,
                            client_metadata: None,
                            uuid: &id(100000 + n),
                            query: mutation,
                            operation_name: Some("SetEmailThreadFolderStates"),
                            variables: &variables,
                            data: &data,
                            link_patches: &[],
                            revalidations: &[],
                            created_at_ms: 1,
                            identity_bindings: &[],
                        },
                        vec![],
                    )
                    .await
                    .unwrap();
            }
            // Reopen to measure a cold capture including optimistic hydration;
            // then measure warm captures with exactly the same 32 root keys.
            let mut engine = Engine::with_capacity(engine.into_storage(), 4096);
            let mut selections = RecordSelectionCache::default();
            let gets = engine.storage().record_get_count();
            let loads = engine.storage().mutation_queue_load_count();
            let started = Instant::now();
            let snapshot = trash_restore::capture(
                &mut engine,
                &mut selections,
                generation,
                mutation,
                Some("SetEmailThreadFolderStates"),
                &requested,
            )
            .await
            .unwrap()
            .unwrap();
            let cold_micros = started.elapsed().as_micros();
            let cold_get_batches = engine.storage().record_get_count() - gets;
            let cold_queue_loads = engine.storage().mutation_queue_load_count() - loads;
            assert_eq!(snapshot.records.len(), 32);
            assert_eq!(cold_queue_loads, 1);
            assert!(cold_get_batches <= usize::try_from(pending).unwrap() + 2);
            let bytes = serde_json::to_vec(&snapshot).unwrap().len();
            let gets = engine.storage().record_get_count();
            let loads = engine.storage().mutation_queue_load_count();
            let mut warm_micros = Vec::new();
            for _ in 0..50 {
                let started = Instant::now();
                let snapshot = trash_restore::capture(
                    &mut engine,
                    &mut selections,
                    generation,
                    mutation,
                    Some("SetEmailThreadFolderStates"),
                    &requested,
                )
                .await
                .unwrap()
                .unwrap();
                warm_micros.push(started.elapsed().as_micros());
                assert_eq!(snapshot.records.len(), 32);
                assert_eq!(serde_json::to_vec(&snapshot).unwrap().len(), bytes);
            }
            let warm_get_batches = engine.storage().record_get_count() - gets;
            let warm_queue_loads = engine.storage().mutation_queue_load_count() - loads;
            assert_eq!(warm_queue_loads, 0);
            assert_eq!(warm_get_batches, 0);
            warm_micros.sort_unstable();
            // Times are diagnostics, never machine-dependent CI budgets.
            eprintln!(
                "trash snapshot cost: records={size} pending={pending} requested=32 returned=32 bytes={bytes} cold_us={cold_micros} cold_get_batches={cold_get_batches} cold_queue_loads={cold_queue_loads} warm_samples=50 warm_p50_us={} warm_p95_us={} warm_get_batches={warm_get_batches} warm_queue_loads={warm_queue_loads}",
                warm_micros[25], warm_micros[47]
            );
        }
    });
}

enum Removal {
    DraftAndSentPreviews,
    AllPreviews,
    InboxSort,
    SentSort,
}

async fn replacement_removals<S: PredicateIndexStorage>(storage: S) {
    let mut engine = Engine::new(storage);
    let mut base = seed();
    base["user"]["soup"]["items"] = json!([row(12)]);
    write(&mut engine, QUERY, &base).await;

    for removal in [
        Removal::DraftAndSentPreviews,
        Removal::AllPreviews,
        Removal::InboxSort,
        Removal::SentSort,
    ] {
        for view in ["ALL", "INBOX", "DRAFTS", "SENT"] {
            assert_eq!(all_keys(&mut engine, filters(), view).await.len(), 1);
        }
        let mut data = base.clone();
        let row = &mut data["user"]["soup"]["items"][0];
        match removal {
            Removal::DraftAndSentPreviews | Removal::AllPreviews => {
                row["mailDraftPreview"] = Value::Null;
                row["mailSentPreview"] = Value::Null;
                if matches!(removal, Removal::AllPreviews) {
                    row["mailAllPreview"] = Value::Null;
                }
            }
            Removal::InboxSort => row["latestInboundMessageTs"] = Value::Null,
            Removal::SentSort => {
                row["cacheProjection"] = json!(
                    encode_cache_projection_supplement(&SoupCacheProjectionSupplement::mail(
                        RecordKey::new(format!("{TYPE}:{}", id(12))).unwrap(),
                        MailCacheProjectionFacts::new(
                            Some(micros("2025-01-03T00:00:00.000003Z")),
                            None,
                            false,
                            false,
                        ),
                    ),)
                    .unwrap()
                );
            }
        }
        let vars = Map::new();
        let updates = projection_updates(
            cache_core::meta::bundled_schema_ref(),
            engine.storage(),
            QUERY,
            None,
            &vars,
            &data,
        )
        .await
        .unwrap();
        assert!(matches!(
            updates.as_slice(),
            [ProjectionMutation::Replace(_)]
        ));
        let (transaction, _) = engine
            .begin_optimistic_write_with_projections(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-0000-0000-000000003000",
                    query: QUERY,
                    operation_name: None,
                    variables: &vars,
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
                optimistic_updates(updates),
            )
            .await
            .unwrap();
        // The durable overlay must keep removals after reopening, not just in
        // the current engine's hot records.
        engine = Engine::new(engine.into_storage());
        for (view, expected) in [
            ("ALL", !matches!(removal, Removal::AllPreviews)),
            (
                "INBOX",
                matches!(removal, Removal::DraftAndSentPreviews | Removal::SentSort),
            ),
            (
                "DRAFTS",
                matches!(removal, Removal::InboxSort | Removal::SentSort),
            ),
            ("SENT", matches!(removal, Removal::InboxSort)),
        ] {
            assert_eq!(
                all_keys(&mut engine, filters(), view).await.len(),
                usize::from(expected),
                "only views using the removed preview or sort should lose the row: {view}",
            );
        }
        let claim = engine
            .claim_next_mutation(MutationClaimRequest {
                owner: "test".into(),
                now_ms: 1,
                lease_expires_at_ms: 100,
            })
            .await
            .unwrap()
            .unwrap();
        engine
            .rollback_optimistic_write(
                transaction,
                MutationClaimToken {
                    owner: "test".into(),
                    generation: claim.lease_generation,
                },
            )
            .await
            .unwrap();
    }
    for view in ["ALL", "INBOX", "DRAFTS", "SENT"] {
        assert_eq!(all_keys(&mut engine, filters(), view).await.len(), 1);
    }
}

async fn optional_sorts<S: PredicateIndexStorage>(storage: S) {
    let mut engine = Engine::new(storage);
    let mut data = seed();
    // Received mail has no outbound timestamp; sent-only and draft-only mail
    // have no inbound timestamp. All are complete, eligible Mail snapshots.
    data["user"]["soup"]["items"] = json!([row(6), row(8), row(3)]);
    for row in data["user"]["soup"]["items"].as_array_mut().unwrap() {
        if row["id"] != id(6) {
            row["latestInboundMessageTs"] = Value::Null;
        }
    }
    write(&mut engine, QUERY, &data).await;
    for row in data["user"]["soup"]["items"].as_array_mut().unwrap() {
        row["isRead"] = json!(true);
    }
    // The received thread remains in ALL/INBOX but its old draft membership
    // must be cleared even though the unrelated SENT sort is absent.
    data["user"]["soup"]["items"][0]["mailDraftPreview"] = Value::Null;
    let vars = Map::new();
    let updates = projection_updates(
        cache_core::meta::bundled_schema_ref(),
        engine.storage(),
        QUERY,
        None,
        &vars,
        &data,
    )
    .await
    .unwrap();
    assert_eq!(updates.len(), 3);
    assert!(
        updates
            .iter()
            .all(|update| matches!(update, ProjectionMutation::Replace(_)))
    );
    let (transaction, _) = engine
        .begin_optimistic_write_with_projections(
            None,
            BeginOptimisticWrite {
                task_dependency_recipe: None,
                client_metadata: None,
                uuid: "00000000-0000-0000-0000-000000003001",
                query: QUERY,
                operation_name: None,
                variables: &vars,
                data: &data,
                link_patches: &[],
                revalidations: &[],
                created_at_ms: 1,
                identity_bindings: &[],
            },
            optimistic_updates(updates),
        )
        .await
        .unwrap();
    engine = Engine::new(engine.into_storage());
    let mut read_filter = filters();
    read_filter["emailFilter"] = json!({"tree":{"literal":{"read":true}}});
    for (view, ids) in [
        ("ALL", vec![3, 6, 8]),
        ("INBOX", vec![6]),
        ("DRAFTS", vec![3]),
        ("SENT", vec![8]),
    ] {
        let mut keys = all_keys(&mut engine, read_filter.clone(), view).await;
        keys.sort();
        assert_eq!(
            keys,
            ids.into_iter()
                .map(|n| format!("{TYPE}:{}", id(n)))
                .collect::<Vec<_>>(),
            "{view}"
        );
    }
    let claim = engine
        .claim_next_mutation(MutationClaimRequest {
            owner: "test".into(),
            now_ms: 1,
            lease_expires_at_ms: 100,
        })
        .await
        .unwrap()
        .unwrap();
    engine
        .rollback_optimistic_write(
            transaction,
            MutationClaimToken {
                owner: "test".into(),
                generation: claim.lease_generation,
            },
        )
        .await
        .unwrap();
    assert!(all_keys(&mut engine, read_filter, "ALL").await.is_empty());
    assert_eq!(all_keys(&mut engine, filters(), "DRAFTS").await.len(), 2);
}

#[test]
fn full_optimism_does_not_create_completeness_without_authority() {
    use cache_core::predicate::{ProjectionMutationLayer, compose_effective_optimistic_projection};
    pollster::block_on(async {
        let mut data = seed();
        data["user"]["soup"]["items"] = json!([row(6)]);
        let updates = projection_updates(
            cache_core::meta::bundled_schema_ref(),
            &InMemoryStorage::new(),
            QUERY,
            None,
            &Map::new(),
            &data,
        )
        .await
        .unwrap();
        let mutations = optimistic_updates(updates);
        let key = RecordKey::new(format!("{TYPE}:{}", id(6))).unwrap();
        for authority in [
            None,
            Some(ProjectionState::Incomplete {
                record_key: key.clone(),
                profile: vocabulary::profile(),
                partition: vocabulary::partition(),
                kind: ProjectionIncompleteKind::Dirty,
            }),
        ] {
            let shadow = compose_effective_optimistic_projection(
                &key,
                authority.as_ref(),
                &[ProjectionMutationLayer {
                    owner: 1,
                    mutations: &mutations,
                }],
            )
            .unwrap()
            .unwrap();
            assert!(matches!(
                shadow.state,
                predicate_index::OptimisticProjectionState::Incomplete { .. }
            ));
        }
    });
}

#[test]
fn memory_optional_sorts_preserve_valid_mail_and_preview_removals() {
    pollster::block_on(optional_sorts(InMemoryStorage::new()));
}

#[test]
fn turso_optional_sorts_preserve_valid_mail_and_preview_removals() {
    pollster::block_on(optional_sorts(
        cache_turso::TursoStorage::open_in_memory("mail-optional-sorts").unwrap(),
    ));
}

#[test]
fn memory_optimistic_replacements_preserve_removals() {
    pollster::block_on(replacement_removals(InMemoryStorage::new()));
}

#[test]
fn turso_optimistic_replacements_preserve_removals() {
    pollster::block_on(replacement_removals(
        cache_turso::TursoStorage::open_in_memory("mail-optimistic-removals").unwrap(),
    ));
}
