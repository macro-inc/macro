use super::*;
use cache_core::store::SyncStorage;
use cache_core::sync::SyncLaneRow;

fn keep_marker(source: &mut cache_core::queue::OptimisticSource, operation: Option<&str>) {
    source.client_metadata = Some(serde_json::json!({ "kept": operation }));
}

#[test]
fn a_permission_clear_keeps_the_queue_and_identity_and_drops_everything_derived() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("permission-clear").unwrap();
        let alias = key("GraphqlSoupDocument:local");
        storage
            .put_batch_with_projections(
                vec![
                    (
                        key("GraphqlSoupDocument:1"),
                        quick_access_document("private", 1),
                    ),
                    (
                        alias.clone(),
                        cache_core::identity::alias_record(&key("GraphqlSoupDocument:1")),
                    ),
                ],
                vec![ProjectionMutation::Replace(authoritative_projection(
                    "GraphqlSoupDocument:1",
                    "viewer",
                ))],
            )
            .await
            .unwrap();
        storage
            .save_sync_lane(
                SyncLaneRow {
                    id: "documents".into(),
                    state: "{}".into(),
                },
                vec![key("GraphqlSoupDocument:1")],
            )
            .await
            .unwrap();
        let readable = storage
            .enqueue_mutation_with_shadow(
                queued("Readable"),
                vec![pending_projection("GraphqlSoupDocument:1", "viewer", 2)],
            )
            .await
            .unwrap();
        let unreadable = storage
            .enqueue_mutation(queued("Unreadable"))
            .await
            .unwrap();
        raw_execute(
            &storage,
            "UPDATE mutation_queue SET attempt_count = 3, last_error = 'retry' WHERE id = ?1",
            vec![Value::from_i64(mutation_id_to_sql(readable).unwrap())],
        );
        // Stored as bytes, which no build writes: not even text to decode.
        raw_execute(
            &storage,
            "UPDATE optimistic_layers SET optimistic_data_json = x'00ff' WHERE mutation_id = ?1",
            vec![Value::from_i64(mutation_id_to_sql(unreadable).unwrap())],
        );
        let before = driver::query(
            &storage.connection(),
            "SELECT id, uuid, query, variables_json, attempt_count, last_error FROM mutation_queue ORDER BY id",
            Vec::new(),
        )
        .unwrap();

        storage
            .clear_keeping_queue(
                vec![(key("__meta:authority"), record("denied"))],
                keep_marker,
            )
            .await
            .unwrap();

        for table in [
            "index_documents",
            "exact_facts",
            "search_documents",
            "optimistic_index_documents",
            "sync_lanes",
            "sync_members",
        ] {
            assert_eq!(
                raw_scalar(&storage, &format!("SELECT count(*) FROM {table}")),
                0,
                "{table}"
            );
        }
        assert_eq!(
            storage
                .get_batch(&[
                    key("GraphqlSoupDocument:1"),
                    alias.clone(),
                    key("__meta:authority")
                ])
                .await
                .unwrap(),
            vec![
                None,
                Some(cache_core::identity::alias_record(&key(
                    "GraphqlSoupDocument:1"
                ))),
                Some(record("denied")),
            ]
        );
        let after = driver::query(
            &storage.connection(),
            "SELECT id, uuid, query, variables_json, attempt_count, last_error FROM mutation_queue ORDER BY id",
            Vec::new(),
        )
        .unwrap();
        assert_eq!(after, before);
        let queue = storage.load_mutation_queue().await.unwrap();
        for (entry, operation) in queue.iter().zip(["Readable", "Unreadable"]) {
            let source =
                cache_core::queue::decode_optimistic_source(&entry.optimistic.optimistic_data_json)
                    .unwrap();
            assert!(cache_core::schema_change::is_retired(&source));
            assert_eq!(
                source.client_metadata,
                Some(serde_json::json!({ "kept": operation }))
            );
            assert!(entry.optimistic.normalized_updates.is_empty());
        }
    });
}

#[test]
fn a_failed_permission_clear_changes_nothing_and_the_next_proof_finishes_it() {
    block_on(async {
        let mut storage = TursoStorage::open_in_memory("permission-clear-fault").unwrap();
        let document = key("GraphqlSoupDocument:1");
        storage
            .put_batch(vec![(
                document.clone(),
                quick_access_document("private", 1),
            )])
            .await
            .unwrap();
        storage.enqueue_mutation(queued("Readable")).await.unwrap();
        let before = storage.load_mutation_queue().await.unwrap();
        let mut engine = cache_core::engine::Engine::new(storage);
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = engine
            .transition_authority(
                "profile",
                initial.generation,
                "team:allowed".into(),
                false,
                keep_marker,
            )
            .await
            .unwrap();

        // The clear's transaction fails after dropping the records.
        engine.storage().arm_fault(TestFault::After {
            site: TestFaultSite::Clear,
            index: 0,
        });
        assert!(
            engine
                .transition_authority(
                    "profile",
                    allowed.authority.generation,
                    "team:denied".into(),
                    true,
                    keep_marker,
                )
                .await
                .is_err()
        );
        // Nothing was half done: the content, the queue and the owner's
        // authority are those before the proof.
        assert_eq!(
            engine.current_authority("profile").await.unwrap(),
            allowed.authority
        );
        assert!(
            engine
                .storage()
                .get_batch(&[document.clone()])
                .await
                .unwrap()[0]
                .is_some()
        );
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap(),
            before
        );

        let denied = engine
            .transition_authority(
                "profile",
                allowed.authority.generation,
                "team:denied".into(),
                true,
                keep_marker,
            )
            .await
            .unwrap();
        assert!(denied.changed);
        assert!(engine.storage().get_batch(&[document]).await.unwrap()[0].is_none());
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap().len(),
            1
        );
    });
}
