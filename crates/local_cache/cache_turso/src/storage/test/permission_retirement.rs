use super::*;
use crate::storage::schema_store::{LAYER_SOURCES, LAYER_UPDATE, RECORD_VALUES};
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
                .get_batch(std::slice::from_ref(&document))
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

#[test]
fn permission_clear_sql_work_stays_linear_when_records_and_queue_double() {
    block_on(async {
        let mut previous = None;
        for count in [1_000_u64, 2_000] {
            let mut storage = TursoStorage::open_in_memory("permission-clear-cost").unwrap();
            storage
                .put_batch_with_projections(
                    (0..count)
                        .map(|index| {
                            (
                                key(&format!("GraphqlSoupDocument:{index}")),
                                quick_access_document("cached document", index),
                            )
                        })
                        .collect(),
                    (0..count)
                        .map(|index| {
                            ProjectionMutation::Replace(authoritative_projection(
                                &format!("GraphqlSoupDocument:{index}"),
                                "viewer",
                            ))
                        })
                        .collect(),
                )
                .await
                .unwrap();
            let queue_count = count / 10;
            for index in 0..queue_count {
                storage
                    .enqueue_mutation_with_shadow(
                        queued("Rename"),
                        vec![pending_projection(
                            &format!("GraphqlSoupDocument:{index}"),
                            "viewer",
                            2,
                        )],
                    )
                    .await
                    .unwrap();
            }
            let connection = storage.connection();
            // Measure the production statements, including rows the identity
            // scan discards. Both scans are intentional: every copy must go.
            for (sql, expected, budget) in [
                (RECORD_VALUES, count, count * 20),
                (LAYER_SOURCES, queue_count, queue_count * 30),
            ] {
                let plan = driver::query(&connection, &format!("EXPLAIN QUERY PLAN {sql}"), vec![])
                    .unwrap()
                    .iter()
                    .map(|row| required_text(row, 3).unwrap())
                    .collect::<Vec<_>>();
                let mut statement = driver::prepare(&connection, sql).unwrap();
                let rows = driver::query_prepared(&mut statement, vec![]).unwrap();
                assert_eq!(rows.len() as u64, expected);
                let steps = statement.metrics().vm_steps;
                assert!(steps < budget, "{count} records: {sql}: {steps} steps");
                if sql == LAYER_SOURCES {
                    assert!(plan.iter().any(|detail| detail.contains("SEARCH")));
                    assert!(
                        plan.iter()
                            .any(|detail| detail.contains("INTEGER PRIMARY KEY"))
                    );
                }
                eprintln!(
                    "permission clear records={count} returned={expected} steps={steps} plan={plan:?}"
                );
            }

            let plan = driver::query(
                &connection,
                &format!("EXPLAIN QUERY PLAN {LAYER_UPDATE}"),
                vec![Value::Null; 3],
            )
            .unwrap()
            .iter()
            .map(|row| required_text(row, 3).unwrap())
            .collect::<Vec<_>>();
            assert!(plan.iter().any(|detail| {
                detail.contains("SEARCH optimistic_layers")
                    && detail.contains("INTEGER PRIMARY KEY")
            }));
            // Rewrite one row with its current source to measure the point
            // update without changing the fixture before the complete clear.
            let mut statement = driver::prepare(&connection, LAYER_UPDATE).unwrap();
            let changed = driver::execute_prepared(
                &mut statement,
                vec![
                    Value::from_i64(1),
                    text("{}"),
                    Value::from_blob(encode_record_updates(&RecordUpdates::new())),
                ],
            )
            .unwrap();
            assert_eq!(changed, 1);
            let update_steps = statement.metrics().vm_steps;
            assert!(update_steps < 200, "point update: {update_steps} steps");
            drop(statement);
            eprintln!(
                "permission clear records={count} point_update_steps={update_steps} plan={plan:?}"
            );

            // The connection totals cover the actual implementation, including
            // table recreation and one overlay update per retained command.
            let before = connection.metrics.read().clone();
            storage
                .clear_keeping_queue(
                    vec![(key("__meta:authority"), record("denied"))],
                    keep_marker,
                )
                .await
                .unwrap();
            let after = connection.metrics.read().clone();
            let steps = after.aggregate.vm_steps - before.aggregate.vm_steps;
            let statements = after.total_statements - before.total_statements;
            let budget = 15_000 + count * 10 + queue_count * 40;
            assert!(steps < budget, "{count} records: clear used {steps} steps");
            if let Some(smaller) = previous {
                assert!(
                    steps <= smaller * 2,
                    "clear grew from {smaller} to {steps} steps"
                );
            }
            previous = Some(steps);
            assert_eq!(raw_scalar(&storage, "SELECT count(*) FROM records"), 1);
            assert_eq!(
                raw_scalar(&storage, "SELECT count(*) FROM index_documents"),
                0
            );
            assert_eq!(
                raw_scalar(&storage, "SELECT count(*) FROM optimistic_index_documents"),
                0
            );
            let queue = storage.load_mutation_queue().await.unwrap();
            assert_eq!(queue.len() as u64, queue_count);
            assert!(queue.iter().all(|entry| {
                entry.optimistic.normalized_updates.is_empty()
                    && cache_core::queue::decode_optimistic_source(
                        &entry.optimistic.optimistic_data_json,
                    )
                    .is_ok_and(|source| cache_core::schema_change::is_retired(&source))
            }));
            eprintln!(
                "permission clear records={count} queue={queue_count} total_steps={steps} statements={statements}"
            );
        }
    });
}
