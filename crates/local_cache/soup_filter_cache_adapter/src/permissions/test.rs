use super::*;
use cache_core::engine::{BeginOptimisticWrite, ReadResult};
use cache_core::normalize::RecordUpdates;
use cache_core::queue::{
    MutationRequest, NewQueuedMutation, PersistedOptimisticLayer, StoredMutation,
    decode_optimistic_source,
};
use cache_core::store::{InMemoryStorage, Storage};
use cache_core::value::{CacheValue, EntityKey, Record};
use pollster::block_on;
use serde_json::json;

const THREAD_QUERY: &str =
    "query { user { id emailThread(id: \"thread\") { __typename id name } } }";
const SAVE_DRAFT: &str = "mutation SaveEmailDraft($input: Input!) { saveEmailDraft(input:$input) { draft { id subject linkId attachmentsDraft { id fileName s3Key } } thread { __typename id name } } }";

fn thread(name: &str) -> Value {
    json!({"user":{"id":"viewer","emailThread":{"__typename":"GraphqlSoupEmailThread","id":"thread","name":name}}})
}

async fn queue_draft_save<S: Storage>(engine: &mut Engine<S>) {
    engine
        .begin_optimistic_write(
            None,
            BeginOptimisticWrite {
                task_dependency_recipe: None,
                uuid: &Uuid::now_v7().to_string(),
                client_metadata: Some(&json!({"draftRevision":4})),
                query: SAVE_DRAFT,
                operation_name: Some("SaveEmailDraft"),
                variables: json!({"input":{"draftId":"draft","bodyText":"authored reply"}})
                    .as_object()
                    .unwrap(),
                data: &json!({"saveEmailDraft":{
                    "draft":{"id":"draft","subject":"copied draft","linkId":"mailbox","attachmentsDraft":[{"id":"file","fileName":"draft.txt","s3Key":"object"}]},
                    "thread":{"__typename":"GraphqlSoupEmailThread","id":"thread","name":"private thread"}
                }}),
                link_patches: &[],
                revalidations: &[],
                identity_bindings: &[],
                created_at_ms: 1,
            },
        )
        .await
        .unwrap();
}

/// A queued write whose stored overlay no longer decodes, as a torn write or
/// an older build can leave one.
fn unreadable_write() -> NewQueuedMutation {
    NewQueuedMutation {
        uuid: Uuid::now_v7(),
        mutation: StoredMutation::new(
            MutationRequest {
                query: "mutation Rename($inputs: [RenameEntityInput!]!) { renameEntities(inputs: $inputs) { results { __typename } } }".into(),
                operation_name: Some("Rename".into()),
                variables_json: json!({"inputs":[]}).to_string(),
                identity: Some("viewer".into()),
            },
            2,
        ),
        optimistic: PersistedOptimisticLayer {
            optimistic_data_json: "@macro-cache/optimistic-source:{torn".into(),
            normalized_updates: RecordUpdates::new(),
        },
    }
}

fn key(kind: &str, id: &str) -> EntityKey<'static> {
    EntityKey::entity(kind, &[id])
}

fn record(fields: &[(&str, CacheValue)]) -> Record {
    Record {
        fields: fields
            .iter()
            .map(|(field, value)| ((*field).into(), value.clone()))
            .collect(),
    }
}

#[test]
fn a_later_transition_keeps_settled_coalescing_identity_and_deletion_tombstones() {
    block_on(async {
        use cache_core::identity::{DELETED_FIELD, MUTATION_UUID_FIELD};
        let draft = key("GraphqlMailDraftEntry", "draft");
        let deleted = key("GraphqlMailPreviewMessage", "deleted");
        let metadata = record(&[
            ("id", CacheValue::String("draft".into())),
            (
                MUTATION_UUID_FIELD,
                CacheValue::String(Uuid::now_v7().to_string()),
            ),
        ]);
        let tombstone = record(&[(DELETED_FIELD, CacheValue::Bool(true))]);
        let mut with_content = metadata.clone();
        with_content.fields.insert(
            "subject".into(),
            CacheValue::String("copied subject".into()),
        );
        let mut storage = InMemoryStorage::new();
        storage
            .put_batch(vec![
                (draft.clone(), with_content),
                (deleted.clone(), tombstone.clone()),
            ])
            .await
            .unwrap();
        let mut engine = Engine::new(storage);
        let before = engine.current_authority("profile").await.unwrap();
        let denied = transition_crm_authority(
            &mut engine,
            "profile",
            before.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        transition_crm_authority(
            &mut engine,
            "profile",
            denied.authority.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        assert_eq!(
            engine.storage().get_batch(&[draft, deleted]).await.unwrap(),
            vec![Some(metadata), Some(tombstone)]
        );
    });
}

#[test]
fn legacy_draft_recovery_keeps_authored_attachments_without_thread_content() {
    let mut source = cache_core::queue::decode_optimistic_source(&json!({
        "saveEmailDraft":{"draft":{
            "id":"draft", "subject":"copied subject", "bodyText":"copied body",
            "linkId":"inbox", "from":{"email":"sender@example.com"},
            "attachmentsDraft":[{"id":"attachment", "fileName":"draft.txt", "s3Key":"draft-key"}],
            "attachmentsForwarded":[{"attachmentId":"forwarded", "filename":"forwarded.txt"}]
        }}
    }).to_string()).unwrap();
    preserve_legacy_draft(&mut source, Some("SaveEmailDraft"));
    let recovery = &source.client_metadata.as_ref().unwrap()["legacyDraftRecovery"];
    assert_eq!(recovery["attachmentsDraft"][0]["s3Key"], "draft-key");
    assert_eq!(
        recovery["attachmentsForwarded"][0]["attachmentId"],
        "forwarded"
    );
    assert_eq!(recovery["linkId"], "inbox");
    assert!(recovery.get("subject").is_none());
    assert!(recovery.get("bodyText").is_none());
}

#[test]
fn authored_inspection_recovers_legacy_draft_without_exposing_its_thread_snapshot() {
    block_on(async {
        use cache_core::engine::BeginOptimisticWrite;
        use cache_core::queue::{MutationClaimRequest, MutationClaimToken};
        let mut engine = Engine::new(InMemoryStorage::new());
        let (id, _) = engine.begin_optimistic_write(None, BeginOptimisticWrite { task_dependency_recipe: None, uuid: &Uuid::now_v7().to_string(), client_metadata: None, query: "mutation SaveEmailDraft($input: Input!) { saveEmailDraft(input:$input) { draft { id subject linkId attachmentsDraft { id fileName s3Key } } thread { __typename id name } } }", operation_name: Some("SaveEmailDraft"), variables: json!({"input":{"draftId":"draft","subject":"authored subject","bodyText":"authored reply"}}).as_object().unwrap(), data: &json!({"saveEmailDraft":{"draft":{"id":"draft","subject":"copied draft","linkId":"mailbox","attachmentsDraft":[{"id":"file","fileName":"draft.txt","s3Key":"object"}]},"thread":{"__typename":"GraphqlSoupEmailThread","id":"thread","name":"private thread"}}}), link_patches: &[], revalidations: &[], identity_bindings: &[], created_at_ms: 1 }).await.unwrap();
        let claim = engine
            .claim_next_mutation(MutationClaimRequest {
                owner: "departed-page".into(),
                now_ms: 10,
                lease_expires_at_ms: 100,
            })
            .await
            .unwrap()
            .unwrap();
        let commands = inspect_authored_mutations(&engine).await.unwrap();
        assert_eq!(commands[0].optimistic_data, json!({}));
        assert_eq!(commands[0].variables["input"]["bodyText"], "authored reply");
        assert_eq!(
            commands[0].client_metadata.as_ref().unwrap()["legacyDraftRecovery"]["attachmentsDraft"]
                [0]["s3Key"],
            "object"
        );
        assert!(
            !serde_json::to_string(&commands)
                .unwrap()
                .contains("private thread")
        );
        // Redacting copied content must preserve the lease needed to release
        // a departed page's claim; the engine still requires its exact token.
        let lease = commands[0].lease.as_ref().unwrap();
        assert_eq!(lease.owner, "departed-page");
        assert_eq!(lease.generation, claim.lease_generation.to_string());
        assert_eq!(lease.expires_at_ms, 100);
        let mut token = MutationClaimToken {
            owner: lease.owner.clone(),
            generation: lease.generation.parse().unwrap(),
        };
        token.generation += 1;
        assert!(
            engine
                .defer_optimistic_write(id, token.clone(), 20, "page left".into(), false)
                .await
                .is_err()
        );
        token.generation -= 1;
        engine
            .defer_optimistic_write(id, token, 20, "page left".into(), false)
            .await
            .unwrap();
        let commands = inspect_authored_mutations(&engine).await.unwrap();
        assert!(commands[0].lease.is_none());
        assert_eq!(commands[0].optimistic_data, json!({}));
    });
}

#[test]
fn first_non_denied_proof_preserves_legacy_offline_snapshots() {
    block_on(async {
        for policy in ["team:allowed", "none"] {
            let keys = [
                key("GraphqlSoupEmailThread", "thread"),
                key("GraphqlSoupEmailMessage", "message"),
                key("GraphqlSoupCrmContact", "contact"),
                key("GraphqlUser", "viewer"),
            ];
            let rows = vec![
                record(&[("name", CacheValue::String("offline subject".into()))]),
                record(&[("bodyText", CacheValue::String("offline body".into()))]),
                record(&[("name", CacheValue::String("offline contact".into()))]),
                record(&[("emailThread", CacheValue::Ref(keys[0].clone()))]),
            ];
            let mut storage = InMemoryStorage::new();
            storage
                .put_batch(keys.iter().cloned().zip(rows.iter().cloned()).collect())
                .await
                .unwrap();
            let mut engine = Engine::new(storage);
            let before = engine.current_authority("profile").await.unwrap();
            assert_eq!(before.policy, None);
            let revision = engine.current_revision();
            let allowed =
                transition_crm_authority(&mut engine, "profile", before.generation, policy.into())
                    .await
                    .unwrap();
            assert!(allowed.authority.ready);
            assert_eq!(allowed.revision, revision);
            assert!(allowed.affected_ops.is_empty());
            assert_eq!(
                engine.storage().get_batch(&keys).await.unwrap(),
                rows.into_iter().map(Some).collect::<Vec<_>>()
            );
            assert!(
                engine
                    .snapshot_is_current(Some(allowed.authority.generation))
                    .await
                    .unwrap()
            );
            let denied = transition_crm_authority(
                &mut engine,
                "profile",
                allowed.authority.generation,
                "team:denied".into(),
            )
            .await
            .unwrap();
            assert!(denied.authority.ready);
            assert!(
                engine
                    .storage()
                    .get_batch(&keys[..3])
                    .await
                    .unwrap()
                    .iter()
                    .all(Option::is_none)
            );
        }
    });
}

#[test]
fn changing_or_leaving_a_team_retires_the_previous_scope() {
    block_on(async {
        for policy in ["none", "other-team:allowed"] {
            let mut engine = Engine::new(InMemoryStorage::new());
            let initial = engine.current_authority("profile").await.unwrap();
            let allowed = transition_crm_authority(
                &mut engine,
                "profile",
                initial.generation,
                "team:allowed".into(),
            )
            .await
            .unwrap();
            let contact = key("GraphqlSoupCrmContact", "contact");
            engine
                .put_records_with_projections(
                    None,
                    vec![(
                        contact.clone(),
                        record(&[("name", CacheValue::String("old team".into()))]),
                    )],
                    vec![],
                )
                .await
                .unwrap();
            transition_crm_authority(
                &mut engine,
                "profile",
                allowed.authority.generation,
                policy.into(),
            )
            .await
            .unwrap();
            assert!(engine.storage().get_batch(&[contact]).await.unwrap()[0].is_none());
        }
    });
}

#[test]
fn a_denial_clears_the_cache_like_an_account_change_and_a_regrant_keeps_what_followed() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        let document = key("GraphqlSoupDocument", "independent");
        let notification = key("GraphqlNotification", "received");
        engine
            .put_records_with_projections(
                None,
                vec![
                    (
                        key("GraphqlSoupCrmContact", "contact"),
                        record(&[("name", CacheValue::String("copied contact".into()))]),
                    ),
                    (
                        document.clone(),
                        record(&[("name", CacheValue::String("offline document".into()))]),
                    ),
                    (
                        notification.clone(),
                        record(&[("text", CacheValue::String("received comment".into()))]),
                    ),
                ],
                vec![],
            )
            .await
            .unwrap();
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("private"),
                None,
            )
            .await
            .unwrap();

        let denied = transition_crm_authority(
            &mut engine,
            "profile",
            allowed.authority.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        assert!(denied.changed);
        assert!(denied.authority.ready);
        // Nothing is kept for being unrelated to CRM: it comes back from the
        // server under the access held now, as after an account change.
        assert!(
            engine
                .storage()
                .get_batch(&[
                    key("GraphqlSoupCrmContact", "contact"),
                    document,
                    notification
                ])
                .await
                .unwrap()
                .iter()
                .all(Option::is_none)
        );
        assert!(matches!(
            engine
                .read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Miss
        ));
        assert!(
            !engine
                .snapshot_is_current(Some(allowed.authority.generation))
                .await
                .unwrap()
        );

        // What is fetched while denied stays through the regrant, which only
        // renews the generation that new responses carry.
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("fetched while denied"),
                None,
            )
            .await
            .unwrap();
        let regranted = transition_crm_authority(
            &mut engine,
            "profile",
            denied.authority.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        assert!(regranted.changed);
        assert!(regranted.affected_ops.is_empty());
        assert_ne!(regranted.authority.generation, denied.authority.generation);
        assert!(matches!(
            engine
                .read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));
        assert!(
            engine
                .snapshot_is_current(Some(regranted.authority.generation))
                .await
                .unwrap()
        );
    });
}

/// Access is checked again on every reconnect. When it is still denied, the
/// check changes nothing: a new generation would retire the session again,
/// restart every load in flight and reconnect, which checks access again.
#[test]
fn a_denial_proven_again_keeps_the_generation_and_what_followed_it() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        let denied = transition_crm_authority(
            &mut engine,
            "profile",
            allowed.authority.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        assert!(denied.changed);
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("fetched while denied"),
                None,
            )
            .await
            .unwrap();
        assert!(matches!(
            engine
                .read_query(Some(7), THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));
        let revision = engine.current_revision();

        let again = transition_crm_authority(
            &mut engine,
            "profile",
            denied.authority.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();

        assert!(!again.changed);
        assert_eq!(again.authority.generation, denied.authority.generation);
        assert!(again.affected_ops.is_empty());
        assert_eq!(engine.current_revision(), revision);
        assert!(matches!(
            engine
                .read_query(Some(7), THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));
    });
}

#[test]
fn a_denial_keeps_queued_writes_and_a_queued_draft_saves_attachment_recovery() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        queue_draft_save(&mut engine).await;
        let before = engine.storage().load_mutation_queue().await.unwrap();
        transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        let after = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].mutation, before[0].mutation);
        assert_eq!(after[0].uuid, before[0].uuid);
        let source = decode_optimistic_source(&after[0].optimistic.optimistic_data_json).unwrap();
        assert_eq!(source.mutation_data, json!({}));
        let metadata = source.client_metadata.unwrap();
        assert_eq!(metadata["draftRevision"], 4);
        assert_eq!(
            metadata["legacyDraftRecovery"]["attachmentsDraft"][0]["s3Key"],
            "object"
        );
        assert!(
            !after[0]
                .optimistic
                .optimistic_data_json
                .contains("private thread")
        );
        // The queue still hydrates and the write can still be sent.
        engine.refresh_optimistic_queue().await.unwrap();
        let commands = inspect_authored_mutations(&engine).await.unwrap();
        assert_eq!(commands[0].variables["input"]["bodyText"], "authored reply");
    });
}

#[test]
fn an_earlier_builds_interrupted_cleanup_finishes_when_the_cache_reopens() {
    block_on(async {
        for policy in ["team:denied", "other-team:allowed", "none"] {
            let mut engine = Engine::new(InMemoryStorage::new());
            let initial = engine.current_authority("profile").await.unwrap();
            let allowed = transition_crm_authority(
                &mut engine,
                "profile",
                initial.generation,
                "team:allowed".into(),
            )
            .await
            .unwrap();
            engine
                .write_query(
                    None,
                    THREAD_QUERY,
                    None,
                    &Default::default(),
                    &thread("old team"),
                    None,
                )
                .await
                .unwrap();
            // The closed marker earlier builds wrote before retiring anything.
            let marker = json!({
                "identity": "profile", "account": allowed.authority.account,
                "generation": Uuid::now_v7(), "policy": policy, "ready": false,
            });
            let mut storage = engine.into_storage();
            storage
                .put_batch(vec![(
                    EntityKey("__meta:authority".into()),
                    record(&[("state", CacheValue::opaque(&marker))]),
                )])
                .await
                .unwrap();
            let mut reopened = Engine::new(storage);
            let resumed = resume_crm_retirement(&mut reopened).await.unwrap().unwrap();
            assert!(resumed.changed);
            assert!(resumed.authority.ready);
            assert_eq!(resumed.authority.policy.as_deref(), Some(policy));
            assert!(
                resume_crm_retirement(&mut reopened)
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(matches!(
                reopened
                    .read_query(None, THREAD_QUERY, None, &Default::default())
                    .await
                    .unwrap(),
                ReadResult::Miss
            ));
        }
    });
}

#[test]
fn a_cold_device_with_an_unreadable_queued_write_still_completes_a_denial() {
    block_on(async {
        let directory = tempfile::tempdir().unwrap();
        let database =
            cache_turso::TursoFileDatabase::new(directory.path().join("cache.turso")).unwrap();
        let mut engine = Engine::new(database.open("viewer").unwrap());
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("private"),
                None,
            )
            .await
            .unwrap();
        queue_draft_save(&mut engine).await;
        let mut original_requests = engine
            .storage()
            .load_mutation_queue()
            .await
            .unwrap()
            .into_iter()
            .map(|entry| (entry.id, entry.mutation.request))
            .collect::<Vec<_>>();
        let mut storage = engine.into_storage();
        let unreadable = unreadable_write();
        let original_request = unreadable.mutation.request.clone();
        let unreadable_id = storage.enqueue_mutation(unreadable).await.unwrap();
        original_requests.push((unreadable_id, original_request));
        storage.try_close().unwrap();

        // The next start: nothing has hydrated the queue yet, and it cannot.
        let mut cold = Engine::new(database.open("viewer").unwrap());
        assert!(cold.refresh_optimistic_queue().await.is_err());
        let current = cold.current_authority("profile").await.unwrap();
        assert_eq!(current, allowed.authority);
        let denied = transition_crm_authority(
            &mut cold,
            "profile",
            current.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        assert!(denied.authority.ready);
        assert!(matches!(
            cold.read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Miss
        ));
        // Both writes stay queued, and the queue hydrates again: the
        // unreadable overlay was retired like every other.
        let queued = cold.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queued.len(), 2);
        assert!(queued.iter().all(|entry| {
            decode_optimistic_source(&entry.optimistic.optimistic_data_json)
                .is_ok_and(|source| cache_core::schema_change::is_retired(&source))
        }));
        cold.refresh_optimistic_queue().await.unwrap();
        cold.into_storage().try_close().unwrap();
        let mut reopened = Engine::new(database.open("viewer").unwrap());
        assert_eq!(
            reopened.current_authority("profile").await.unwrap(),
            denied.authority
        );
        assert_eq!(
            reopened.storage().load_mutation_queue().await.unwrap(),
            queued
        );
        // Both commands remain dispatchable after the cold denial, including
        // the command whose copied overlay could not be decoded.
        let mut sender = reopened.into_storage();
        for (expected_id, expected_request) in original_requests {
            let claimed = sender
                .claim_next_mutation(cache_core::queue::MutationClaimRequest {
                    owner: "sender".into(),
                    now_ms: 100,
                    lease_expires_at_ms: 200,
                })
                .await
                .unwrap()
                .expect("queued command remains sendable");
            assert_eq!(claimed.queued.id, expected_id);
            assert_eq!(claimed.queued.mutation.request, expected_request);
            sender
                .complete_mutation(
                    claimed.queued.id,
                    cache_core::queue::MutationClaimToken {
                        owner: "sender".into(),
                        generation: claimed.lease_generation,
                    },
                    vec![],
                )
                .await
                .unwrap();
        }
        assert!(sender.load_mutation_queue().await.unwrap().is_empty());
    });
}

#[test]
fn a_denial_while_a_record_is_open_discards_its_snapshot_and_its_next_read_misses() {
    block_on(async {
        const OPEN_RECORD: u64 = 7;
        const OPEN_SESSION: u64 = 8;
        const SESSION_QUERY: &str =
            "query { user { id agentSession(sessionId: \"session\") { __typename id } } }";
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("open"),
                None,
            )
            .await
            .unwrap();
        engine
            .write_query(
                None,
                SESSION_QUERY,
                None,
                &Default::default(),
                &json!({"user":{"id":"viewer","agentSession":{"__typename":"GraphqlSoupAgentSession","id":"session"}}}),
                None,
            )
            .await
            .unwrap();
        // Each open view reads, and so registers, what it shows.
        for (op, query) in [(OPEN_RECORD, THREAD_QUERY), (OPEN_SESSION, SESSION_QUERY)] {
            assert!(matches!(
                engine
                    .read_query(Some(op), query, None, &Default::default())
                    .await
                    .unwrap(),
                ReadResult::Hit { .. }
            ));
        }
        let denied = transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        // Both views refetch, the unrelated one too, as after an account change.
        for (op, query) in [(OPEN_RECORD, THREAD_QUERY), (OPEN_SESSION, SESSION_QUERY)] {
            assert!(denied.affected_ops.contains(&op));
            assert!(matches!(
                engine
                    .read_query(Some(op), query, None, &Default::default())
                    .await
                    .unwrap(),
                ReadResult::Miss
            ));
        }
        // A response either view fetched before the denial is rejected.
        assert!(
            !engine
                .snapshot_is_current(Some(initial.generation))
                .await
                .unwrap()
        );
    });
}

#[test]
fn a_denial_clears_an_already_loaded_team_activity_feed_including_merge_names() {
    block_on(async {
        const QUERY: &str = r#"query MyActivity($input: ActivityFeedInput!) {
            user { id activity(input: $input) { items {
                __typename id entityType entityId action { __typename
                    ... on GraphqlActivityRecordMerged { merged { id name } }
                }
            } nextCursor } }
        }"#;
        let variables = json!({"input":{"scope":"TEAM","limit":50}});
        let data = json!({"user":{"id":"viewer","activity":{
            "items":[{"__typename":"GraphqlActivityEvent","id":"merge-event",
                "entityType":"CRM_COMPANY","entityId":"kept-company",
                "action":{"__typename":"GraphqlActivityRecordMerged",
                    "merged":[{"id":"removed-company","name":"Private company"}]}}],
            "nextCursor":null
        }}});
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = transition_crm_authority(
            &mut engine,
            "profile",
            initial.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        engine
            .write_query(
                None,
                QUERY,
                Some("MyActivity"),
                variables.as_object().unwrap(),
                &data,
                None,
            )
            .await
            .unwrap();
        assert!(matches!(
            engine
                .read_query(
                    Some(13),
                    QUERY,
                    Some("MyActivity"),
                    variables.as_object().unwrap()
                )
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));
        let denied = transition_crm_authority(
            &mut engine,
            "profile",
            allowed.authority.generation,
            "team:denied".into(),
        )
        .await
        .unwrap();
        assert!(denied.affected_ops.contains(&13));
        assert!(matches!(
            engine
                .read_query(
                    Some(13),
                    QUERY,
                    Some("MyActivity"),
                    variables.as_object().unwrap()
                )
                .await
                .unwrap(),
            ReadResult::Miss
        ));
        assert!(
            engine
                .storage()
                .get_batch(&[key("GraphqlActivityEvent", "merge-event")])
                .await
                .unwrap()[0]
                .is_none()
        );
        // A new read in the same owner gets only what the denied server returns.
        let empty = json!({"user":{"id":"viewer","activity":{"items":[],"nextCursor":null}}});
        engine
            .write_query(
                None,
                QUERY,
                Some("MyActivity"),
                variables.as_object().unwrap(),
                &empty,
                None,
            )
            .await
            .unwrap();
        let ReadResult::Hit { data, .. } = engine
            .read_query(
                Some(13),
                QUERY,
                Some("MyActivity"),
                variables.as_object().unwrap(),
            )
            .await
            .unwrap()
        else {
            panic!("fresh denied feed must be readable")
        };
        assert_eq!(data["user"]["activity"]["items"], json!([]));
    });
}

#[test]
fn same_team_visibility_revision_advance_clears_projections_and_keeps_commands_while_deduping_and_rejecting_regressions()
 {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let initial = engine.current_authority("profile").await.unwrap();
        let allowed = transition_crm_authority_with_revision(
            &mut engine,
            "profile",
            initial.generation,
            "team:allowed".into(),
            Some(0),
        )
        .await
        .unwrap();
        assert!(!allowed.changed);
        assert_eq!(allowed.authority.generation, initial.generation);
        assert_eq!(allowed.authority.visibility_revision, Some(0));

        // Seed a cached thread query and an authored optimistic draft save.
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("shared before privacy"),
                None,
            )
            .await
            .unwrap();
        assert!(matches!(
            engine
                .read_query(Some(7), THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));
        queue_draft_save(&mut engine).await;

        // Repeated proof at the same revision is a no-op.
        let repeated = transition_crm_authority_with_revision(
            &mut engine,
            "profile",
            allowed.authority.generation,
            "team:allowed".into(),
            Some(0),
        )
        .await
        .unwrap();
        assert!(!repeated.changed);
        assert!(matches!(
            engine
                .read_query(Some(7), THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));

        // Advancing visibility_revision on the same team clears projections,
        // rotates generation, rejects late pre-clear snapshots, and preserves queued mutations.
        let advanced = transition_crm_authority_with_revision(
            &mut engine,
            "profile",
            allowed.authority.generation,
            "team:allowed".into(),
            Some(1),
        )
        .await
        .unwrap();
        assert!(advanced.changed);
        assert_ne!(advanced.authority.generation, allowed.authority.generation);
        assert_eq!(advanced.authority.visibility_revision, Some(1));
        assert!(advanced.affected_ops.contains(&7));
        assert!(matches!(
            engine
                .read_query(Some(7), THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Miss
        ));
        // Late response stamped with the pre-clear generation fails snapshot_is_current.
        assert!(
            !engine
                .snapshot_is_current(Some(allowed.authority.generation))
                .await
                .unwrap()
        );
        assert!(
            engine
                .snapshot_is_current(Some(advanced.authority.generation))
                .await
                .unwrap()
        );
        // Authored command queue and draft recovery metadata survive.
        let queued = inspect_authored_mutations(&engine).await.unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(
            queued[0].client_metadata.as_ref().unwrap()["legacyDraftRecovery"]["linkId"],
            "mailbox"
        );

        // A delayed regressed proof (0 < 1) is rejected as StaleAuthority.
        assert!(matches!(
            transition_crm_authority_with_revision(
                &mut engine,
                "profile",
                advanced.authority.generation,
                "team:allowed".into(),
                Some(0),
            )
            .await,
            Err(EngineError::StaleAuthority)
        ));

        // An older server omitting visibility_revision during rollback keeps the high-water mark.
        let fallback = transition_crm_authority_with_revision(
            &mut engine,
            "profile",
            advanced.authority.generation,
            "team:allowed".into(),
            None,
        )
        .await
        .unwrap();
        assert!(!fallback.changed);
        assert_eq!(fallback.authority.visibility_revision, Some(1));

        // Interrupted clear with a visibility_revision marker finishes on reopen.
        engine
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("written before crash"),
                None,
            )
            .await
            .unwrap();
        let marker = json!({
            "identity": "profile",
            "account": advanced.authority.account,
            "generation": Uuid::now_v7(),
            "policy": "team:allowed",
            "visibilityRevision": 2,
            "ready": false,
        });
        let mut storage = engine.into_storage();
        storage
            .put_batch(vec![(
                EntityKey("__meta:authority".into()),
                record(&[("state", CacheValue::opaque(&marker))]),
            )])
            .await
            .unwrap();
        let mut reopened = Engine::new(storage);
        let resumed = resume_crm_retirement(&mut reopened).await.unwrap().unwrap();
        assert!(resumed.changed);
        assert!(resumed.authority.ready);
        assert_eq!(resumed.authority.visibility_revision, Some(2));
        assert!(matches!(
            reopened
                .read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Miss
        ));
    });
}

#[test]
fn legacy_ready_snapshots_keep_storage_at_revision_zero_and_clear_when_upgraded_into_nonzero_revision()
 {
    block_on(async {
        // 1. Legacy ready snapshot (visibility_revision: None) -> Some(0) preserves storage and generation.
        let mut engine_zero = Engine::new(InMemoryStorage::new());
        let g0 = engine_zero.current_authority("profile").await.unwrap();
        let legacy = transition_crm_authority(
            &mut engine_zero,
            "profile",
            g0.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        assert_eq!(legacy.authority.visibility_revision, None);
        engine_zero
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("offline snapshot"),
                None,
            )
            .await
            .unwrap();
        let adopted = transition_crm_authority_with_revision(
            &mut engine_zero,
            "profile",
            legacy.authority.generation,
            "team:allowed".into(),
            Some(0),
        )
        .await
        .unwrap();
        assert!(!adopted.changed);
        assert_eq!(adopted.authority.generation, legacy.authority.generation);
        assert_eq!(adopted.authority.visibility_revision, Some(0));
        assert!(matches!(
            engine_zero
                .read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Hit { .. }
        ));

        // 2. Legacy ready snapshot (visibility_revision: None) -> Some(3) clears storage.
        let mut engine_nonzero = Engine::new(InMemoryStorage::new());
        let g1 = engine_nonzero.current_authority("profile").await.unwrap();
        let legacy_nonzero = transition_crm_authority(
            &mut engine_nonzero,
            "profile",
            g1.generation,
            "team:allowed".into(),
        )
        .await
        .unwrap();
        engine_nonzero
            .write_query(
                None,
                THREAD_QUERY,
                None,
                &Default::default(),
                &thread("pre-privacy snapshot"),
                None,
            )
            .await
            .unwrap();
        let retired = transition_crm_authority_with_revision(
            &mut engine_nonzero,
            "profile",
            legacy_nonzero.authority.generation,
            "team:allowed".into(),
            Some(3),
        )
        .await
        .unwrap();
        assert!(retired.changed);
        assert_ne!(
            retired.authority.generation,
            legacy_nonzero.authority.generation
        );
        assert_eq!(retired.authority.visibility_revision, Some(3));
        assert!(matches!(
            engine_nonzero
                .read_query(None, THREAD_QUERY, None, &Default::default())
                .await
                .unwrap(),
            ReadResult::Miss
        ));
    });
}
