//! Durable optimistic mutation tests: enqueue/read/claim/retry/commit/fail,
//! strict ordering, and lifecycle resets.

use cache_core::engine::{
    BeginOptimisticWrite, CommitOptimisticWriteResult, DeferOptimisticWriteResult, Engine,
    EngineError, InitialClaimOutcome, NetworkWrite, ReadResult,
};
use cache_core::predicate::{OptimisticUpsertReconciliation, ProjectionMutation};
use cache_core::queue::{
    ClaimedMutation, MutationClaimRequest, MutationClaimToken, MutationId, MutationLeaseInspection,
    MutationUpsertResult, NewQueuedMutation, QueuedMutation,
};
use cache_core::store::{InMemoryStorage, Storage};
use cache_core::value::{CacheValue, EntityKey, Record};
use pollster::block_on;
use serde_json::{Value as Json, json};
use std::sync::atomic::{AtomicBool, Ordering};

const QUERY: &str = r#"
query Soup($input: SoupInput!) {
  user {
    id
    soup(input: $input) {
      items {
        __typename
        id
        ... on GraphqlSoupDocument {
          properties {
            id
            displayName
            value {
              __typename
              ... on GraphqlStringPropertyValue { stringValue: value }
            }
          }
        }
      }
      nextCursor
    }
  }
}
"#;

const MUTATION: &str = r#"
mutation SetEntityProperty($input: SetEntityPropertyInput!) {
  setEntityProperty(input: $input) {
    id
    displayName
    value {
      __typename
      ... on GraphqlStringPropertyValue { stringValue: value }
    }
  }
}
"#;

const PROPERTY_KEY: &str = "GraphqlProperty:prop-1";

#[derive(Debug, Default)]
struct ClaimFailingStorage {
    inner: InMemoryStorage,
    fail_next_claim: bool,
    fail_next_queue_load: AtomicBool,
    fail_next_get: AtomicBool,
    fail_next_put: AtomicBool,
    fail_next_projection_load: AtomicBool,
    gets: std::sync::Mutex<Vec<String>>,
}

impl ClaimFailingStorage {
    fn new() -> Self {
        Self {
            inner: InMemoryStorage::new(),
            fail_next_claim: true,
            fail_next_queue_load: AtomicBool::new(false),
            fail_next_get: AtomicBool::new(false),
            fail_next_put: AtomicBool::new(false),
            fail_next_projection_load: AtomicBool::new(false),
            gets: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn reconciliation_failing() -> Self {
        Self {
            inner: InMemoryStorage::new(),
            fail_next_claim: false,
            fail_next_queue_load: AtomicBool::new(false),
            fail_next_get: AtomicBool::new(false),
            fail_next_put: AtomicBool::new(false),
            fail_next_projection_load: AtomicBool::new(false),
            gets: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn fail_next_queue_load(&self) {
        self.fail_next_queue_load.store(true, Ordering::Relaxed);
    }

    fn fail_next_get(&self) {
        self.fail_next_get.store(true, Ordering::Relaxed);
    }

    fn fail_next_put(&self) {
        self.fail_next_put.store(true, Ordering::Relaxed);
    }

    fn fail_next_projection_load(&self) {
        self.fail_next_projection_load
            .store(true, Ordering::Relaxed);
    }

    /// The record keys read from storage since the last call.
    fn take_gets(&self) -> Vec<String> {
        std::mem::take(&mut self.gets.lock().unwrap())
    }
}

impl Storage for ClaimFailingStorage {
    type Error = std::io::Error;
    async fn record_keys(
        &self,
        typename: &str,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<EntityKey<'static>>, Self::Error> {
        Ok(self
            .inner
            .record_keys(typename, after_id, limit)
            .await
            .unwrap())
    }

    async fn read_people_sql(
        &self,
        viewer: &str,
        plan: &cache_core::people::sql::PeopleSqlPlan,
    ) -> Result<cache_core::people::sql::PeopleSqlResult, Self::Error> {
        Ok(self.inner.read_people_sql(viewer, plan).await.unwrap())
    }

    async fn scan_contact_records(
        &self,
        after: Option<&str>,
        limit: usize,
        visit: impl FnMut(&EntityKey<'_>, &Record) + maybe_send::MaybeSend,
    ) -> Result<Option<String>, Self::Error> {
        Ok(self
            .inner
            .scan_contact_records(after, limit, visit)
            .await
            .unwrap())
    }

    async fn visit_name_search(
        &self,
        read: &mut cache_core::people::name_search::reader::NameSearchRead<'_>,
    ) -> Result<(), Self::Error> {
        self.inner.visit_name_search(read).await.unwrap();
        Ok(())
    }

    async fn visit_contact_records(
        &self,
        query: &cache_core::search::SearchQuery,
        visit: impl FnMut(&EntityKey<'_>, &Record) + maybe_send::MaybeSend,
    ) -> Result<(), Self::Error> {
        self.inner
            .visit_contact_records(query, visit)
            .await
            .unwrap();
        Ok(())
    }

    async fn visit_search_documents(
        &self,
        profile: cache_core::search::SearchProfile,
        bucket: &str,
        query: &cache_core::search::SearchQuery,
        visit: impl FnMut(cache_core::search::SearchDocumentRef<'_>) + maybe_send::MaybeSend,
    ) -> Result<usize, Self::Error> {
        Ok(self
            .inner
            .visit_search_documents(profile, bucket, query, visit)
            .await
            .unwrap())
    }

    async fn get_batch(&self, keys: &[EntityKey<'_>]) -> Result<Vec<Option<Record>>, Self::Error> {
        if self.fail_next_get.swap(false, Ordering::Relaxed) {
            return Err(std::io::Error::other("injected record read failure"));
        }
        self.gets
            .lock()
            .unwrap()
            .extend(keys.iter().map(ToString::to_string));
        Ok(self.inner.get_batch(keys).await.unwrap())
    }

    async fn put_batch(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<(), Self::Error> {
        self.inner.put_batch(entries).await.unwrap();
        Ok(())
    }

    async fn put_batch_with_projections(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        if self.fail_next_put.swap(false, Ordering::Relaxed) {
            return Err(std::io::Error::other("injected record write failure"));
        }
        self.inner
            .put_batch_with_projections(entries, projections)
            .await
            .unwrap();
        Ok(())
    }

    async fn load_projection_states(
        &self,
        keys: &[predicate_index::RecordKey],
    ) -> Result<Vec<Option<cache_core::predicate::ProjectionState>>, Self::Error> {
        if self
            .fail_next_projection_load
            .swap(false, Ordering::Relaxed)
        {
            return Err(std::io::Error::other("injected projection read failure"));
        }
        // As the trait default this storage used before.
        Ok(vec![None; keys.len()])
    }

    async fn delete_batch(&mut self, keys: &[EntityKey<'static>]) -> Result<(), Self::Error> {
        self.inner.delete_batch(keys).await.unwrap();
        Ok(())
    }

    async fn upsert_mutation_with_shadow(
        &mut self,
        entry: NewQueuedMutation,
        now_ms: i64,
        reconciliation: OptimisticUpsertReconciliation,
    ) -> Result<MutationUpsertResult, Self::Error> {
        Ok(self
            .inner
            .upsert_mutation_with_shadow(entry, now_ms, reconciliation)
            .await
            .unwrap())
    }

    async fn load_mutation_queue(&self) -> Result<Vec<QueuedMutation>, Self::Error> {
        if self.fail_next_queue_load.swap(false, Ordering::Relaxed) {
            return Err(std::io::Error::other(
                "injected reconciliation queue load failure",
            ));
        }
        Ok(self.inner.load_mutation_queue().await.unwrap())
    }

    async fn claim_next_mutation(
        &mut self,
        request: MutationClaimRequest,
    ) -> Result<Option<ClaimedMutation>, Self::Error> {
        if std::mem::take(&mut self.fail_next_claim) {
            return Err(std::io::Error::other("injected claim failure"));
        }
        Ok(self.inner.claim_next_mutation(request).await.unwrap())
    }

    async fn defer_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        next_attempt_at_ms: i64,
        error: String,
        server_failure: bool,
    ) -> Result<bool, Self::Error> {
        Ok(self
            .inner
            .defer_mutation(id, claim, next_attempt_at_ms, error, server_failure)
            .await
            .unwrap())
    }

    async fn complete_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
    ) -> Result<bool, Self::Error> {
        Ok(self
            .inner
            .complete_mutation(id, claim, entries)
            .await
            .unwrap())
    }

    async fn complete_mutation_with_projections(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<bool, Self::Error> {
        Ok(self
            .inner
            .complete_mutation_with_projections(id, claim, entries, projections)
            .await
            .unwrap())
    }

    async fn discard_mutation(
        &mut self,
        id: MutationId,
        claim: MutationClaimToken,
    ) -> Result<bool, Self::Error> {
        Ok(self.inner.discard_mutation(id, claim).await.unwrap())
    }

    async fn clear(&mut self) -> Result<(), Self::Error> {
        self.inner.clear().await.unwrap();
        Ok(())
    }

    async fn reset_with_records(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        projections: Vec<ProjectionMutation>,
    ) -> Result<(), Self::Error> {
        self.inner
            .reset_with_records(entries, projections)
            .await
            .unwrap();
        Ok(())
    }

    async fn clear_keeping_queue(
        &mut self,
        entries: Vec<(EntityKey<'static>, Record)>,
        keep: cache_core::queue::KeepAuthored,
    ) -> Result<(), Self::Error> {
        self.inner.clear_keeping_queue(entries, keep).await.unwrap();
        Ok(())
    }
}

fn query_vars() -> serde_json::Map<String, Json> {
    let Json::Object(map) = json!({ "input": { "limit": 10 } }) else {
        unreachable!()
    };
    map
}

fn mutation_vars(value: &str) -> serde_json::Map<String, Json> {
    let Json::Object(map) = json!({
        "input": {
            "entityType": "DOCUMENT",
            "entityId": "doc-1",
            "propertyDefinitionId": "def-1",
            "value": { "string": value }
        }
    }) else {
        unreachable!()
    };
    map
}

fn soup_page(display_name: &str, value: &str) -> Json {
    json!({
        "user": {
            "id": "user-1",
            "soup": {
                "items": [{
                    "__typename": "GraphqlSoupDocument",
                    "id": "doc-1",
                    "properties": [{
                        "id": "prop-1",
                        "displayName": display_name,
                        "value": {
                            "__typename": "GraphqlStringPropertyValue",
                            "stringValue": value
                        }
                    }]
                }],
                "nextCursor": null
            }
        }
    })
}

fn mutation_response(display_name: &str, value: &str) -> Json {
    json!({
        "setEntityProperty": {
            "id": "prop-1",
            "displayName": display_name,
            "value": {
                "__typename": "GraphqlStringPropertyValue",
                "stringValue": value
            }
        }
    })
}

fn property_of(data: &Json) -> &Json {
    &data["user"]["soup"]["items"][0]["properties"][0]
}

async fn engine_with_base(display_name: &str, value: &str) -> Engine<InMemoryStorage> {
    let mut engine = Engine::new(InMemoryStorage::new());
    engine
        .write_query(
            None,
            QUERY,
            Some("Soup"),
            &query_vars(),
            &soup_page(display_name, value),
            None,
        )
        .await
        .unwrap();
    engine
}

async fn reconciliation_engine() -> (Engine<ClaimFailingStorage>, MutationId) {
    let mut engine = Engine::new(ClaimFailingStorage::reconciliation_failing());
    engine
        .write_query(
            None,
            QUERY,
            Some("Soup"),
            &query_vars(),
            &soup_page("Status", "todo"),
            None,
        )
        .await
        .unwrap();
    let (transaction, _) = engine
        .begin_optimistic_write(
            None,
            BeginOptimisticWrite {
                task_dependency_recipe: None,
                client_metadata: None,
                uuid: "00000000-0000-4000-8000-000000000005",
                query: MUTATION,
                operation_name: Some("SetEntityProperty"),
                variables: &mutation_vars("doing"),
                data: &mutation_response("Status", "doing"),
                link_patches: &[],
                revalidations: &[],
                created_at_ms: 123,
                identity_bindings: &[],
            },
        )
        .await
        .unwrap();
    (engine, transaction)
}

async fn claim_reconciliation_head(engine: &mut Engine<ClaimFailingStorage>) -> MutationClaimToken {
    let claimed = engine
        .claim_next_mutation(MutationClaimRequest {
            owner: "runner".into(),
            now_ms: 123,
            lease_expires_at_ms: 1_123,
        })
        .await
        .unwrap()
        .expect("queue head");
    MutationClaimToken {
        owner: "runner".into(),
        generation: claimed.lease_generation,
    }
}

async fn read_hit(engine: &mut Engine<InMemoryStorage>, op: Option<u64>) -> Json {
    match engine
        .read_query(op, QUERY, Some("Soup"), &query_vars())
        .await
        .unwrap()
    {
        ReadResult::Hit { data } => data,
        ReadResult::Miss => panic!("expected hit"),
    }
}

async fn claim_head(
    engine: &mut Engine<InMemoryStorage>,
    owner: &str,
    now_ms: i64,
) -> (u64, MutationClaimToken) {
    let claimed = engine
        .claim_next_mutation(MutationClaimRequest {
            owner: owner.into(),
            now_ms,
            lease_expires_at_ms: now_ms + 1_000,
        })
        .await
        .unwrap()
        .expect("queue head");
    let id = claimed.queued.id;
    (
        id,
        MutationClaimToken {
            owner: owner.into(),
            generation: claimed.lease_generation,
        },
    )
}

async fn begin_value(
    engine: &mut Engine<InMemoryStorage>,
    uuid: &str,
    value: &str,
    created_at_ms: i64,
) -> MutationId {
    let variables = mutation_vars(value);
    let data = mutation_response("Status", value);
    engine
        .begin_optimistic_write(
            None,
            BeginOptimisticWrite {
                task_dependency_recipe: None,
                client_metadata: None,
                uuid,
                query: MUTATION,
                operation_name: Some("SetEntityProperty"),
                variables: &variables,
                data: &data,
                link_patches: &[],
                revalidations: &[],
                created_at_ms,
                identity_bindings: &[],
            },
        )
        .await
        .unwrap()
        .0
}

async fn durable_value(engine: &Engine<InMemoryStorage>) -> Option<String> {
    let records = engine
        .storage()
        .get_batch(&[EntityKey(PROPERTY_KEY.to_string().into())])
        .await
        .unwrap();
    let record = records.into_iter().next().flatten()?;
    let CacheValue::Object(value) = record.fields.get("value")? else {
        return None;
    };
    match value.get("value") {
        Some(CacheValue::String(value)) => Some(value.clone()),
        _ => None,
    }
}

#[test]
fn mutation_inspection_preserves_metadata_without_claiming_or_changing_leases() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let variables = mutation_vars("local edit");
        let data = mutation_response("Status", "local edit");
        let metadata = json!({"kind": "email-draft", "revision": 10});
        let (id, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    uuid: "00000000-0000-4000-8000-000000000030",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &variables,
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    identity_bindings: &[],
                    created_at_ms: 1,
                    client_metadata: Some(&metadata),
                },
            )
            .await
            .unwrap();
        let before = engine.storage().load_mutation_queue().await.unwrap();
        let inspected = engine.inspect_mutations().await.unwrap();
        assert_eq!(inspected.len(), 1);
        assert_eq!(inspected[0].transaction_id, id.to_string());
        assert_eq!(inspected[0].client_metadata, Some(metadata.clone()));
        assert_eq!(inspected[0].optimistic_data, data);
        assert_eq!(
            inspected[0].variables,
            serde_json::to_value(&variables).unwrap()
        );
        assert!(
            !inspected[0]
                .variables
                .to_string()
                .contains("clientMetadata")
        );
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap(),
            before
        );

        let claimed = engine
            .claim_next_mutation(MutationClaimRequest {
                owner: "runner".into(),
                now_ms: 10,
                lease_expires_at_ms: 100,
            })
            .await
            .unwrap()
            .unwrap();
        let before = engine.storage().load_mutation_queue().await.unwrap();
        let inspected = engine.inspect_mutations().await.unwrap();
        assert_eq!(inspected[0].client_metadata, Some(metadata));
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap(),
            before
        );
        assert_eq!(claimed.queued.mutation.attempt_count, 1);
        assert!(
            engine
                .claim_next_mutation(MutationClaimRequest {
                    owner: "another-runner".into(),
                    now_ms: 20,
                    lease_expires_at_ms: 200,
                })
                .await
                .unwrap()
                .is_none()
        );
        // The lease names its claim, so a runner can release one whose owner
        // has gone; settling still needs the owner and generation.
        assert_eq!(
            inspected[0].lease,
            Some(MutationLeaseInspection {
                owner: "runner".into(),
                generation: claimed.lease_generation.to_string(),
                expires_at_ms: 100,
            })
        );
        let wire = serde_json::to_value(&inspected[0]).unwrap();
        assert_eq!(
            wire["lease"],
            json!({"owner": "runner", "generation": "1", "expiresAtMs": 100})
        );
        assert!(wire.get("leaseGeneration").is_none());

        engine
            .defer_optimistic_write(
                id,
                MutationClaimToken {
                    owner: "runner".into(),
                    generation: claimed.lease_generation,
                },
                10,
                "lease owner left".into(),
                false,
            )
            .await
            .unwrap();
        let inspected = engine.inspect_mutations().await.unwrap();
        assert_eq!(inspected[0].lease, None);
        let wire = serde_json::to_value(&inspected[0]).unwrap();
        assert!(wire.get("lease").is_none());
    });
}

#[test]
fn begin_persists_mutation_and_optimistic_layer() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        read_hit(&mut engine, Some(1)).await;
        let (transaction, result) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000006",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 123,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();

        assert!(result.affected_ops.contains(&1));
        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, transaction);
        assert_eq!(queued[0].mutation.created_at_ms, 123);
        assert_eq!(
            queued[0].mutation.request.operation_name.as_deref(),
            Some("SetEntityProperty")
        );

        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("doing"));
        assert_eq!(durable_value(&engine).await.as_deref(), Some("todo"));
    });
}

#[test]
fn enqueue_claims_new_mutation_when_queue_was_empty() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let result = engine
            .enqueue_optimistic_mutation(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000007",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 123,
                    identity_bindings: &[],
                },
                MutationClaimRequest {
                    owner: "runner".into(),
                    now_ms: 123,
                    lease_expires_at_ms: 1_123,
                },
            )
            .await
            .unwrap();

        let InitialClaimOutcome::Claimed(claimed) = result.initial_claim else {
            panic!("new strict queue head should be claimed")
        };
        assert_eq!(claimed.queued.id, result.transaction_id);
        assert_eq!(claimed.queued.mutation.attempt_count, 1);
    });
}

#[test]
fn enqueue_claims_older_strict_head() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let (older, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000008",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("older"),
                    data: &mutation_response("Status", "older"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let result = engine
            .enqueue_optimistic_mutation(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000009",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("new"),
                    data: &mutation_response("Status", "new"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 2,
                    identity_bindings: &[],
                },
                MutationClaimRequest {
                    owner: "runner".into(),
                    now_ms: 10,
                    lease_expires_at_ms: 1_010,
                },
            )
            .await
            .unwrap();

        assert!(older < result.transaction_id);
        let InitialClaimOutcome::Claimed(claimed) = result.initial_claim else {
            panic!("older strict queue head should be claimed")
        };
        assert_eq!(claimed.queued.id, older);
    });
}

#[test]
fn enqueue_does_not_skip_a_leased_or_deferred_head() {
    block_on(async {
        for deferred in [false, true] {
            let mut engine = engine_with_base("Status", "todo").await;
            let (older, _) = engine
                .begin_optimistic_write(
                    None,
                    BeginOptimisticWrite {
                        task_dependency_recipe: None,
                        client_metadata: None,
                        uuid: "00000000-0000-4000-8000-000000000010",
                        query: MUTATION,
                        operation_name: Some("SetEntityProperty"),
                        variables: &mutation_vars("older"),
                        data: &mutation_response("Status", "older"),
                        link_patches: &[],
                        revalidations: &[],
                        created_at_ms: 1,
                        identity_bindings: &[],
                    },
                )
                .await
                .unwrap();
            let (_, claim) = claim_head(&mut engine, "first-runner", 10).await;
            if deferred {
                engine
                    .defer_optimistic_write(older, claim, 500, "offline".into(), false)
                    .await
                    .unwrap();
            }

            let result = engine
                .enqueue_optimistic_mutation(
                    None,
                    BeginOptimisticWrite {
                        task_dependency_recipe: None,
                        client_metadata: None,
                        uuid: "00000000-0000-4000-8000-000000000011",
                        query: MUTATION,
                        operation_name: Some("SetEntityProperty"),
                        variables: &mutation_vars("new"),
                        data: &mutation_response("Status", "new"),
                        link_patches: &[],
                        revalidations: &[],
                        created_at_ms: 20,
                        identity_bindings: &[],
                    },
                    MutationClaimRequest {
                        owner: "second-runner".into(),
                        now_ms: 20,
                        lease_expires_at_ms: 1_020,
                    },
                )
                .await
                .unwrap();

            assert!(matches!(
                result.initial_claim,
                InitialClaimOutcome::NotRunnable
            ));
            assert_eq!(
                engine.storage().load_mutation_queue().await.unwrap().len(),
                2
            );
            let data = read_hit(&mut engine, None).await;
            assert_eq!(property_of(&data)["value"]["stringValue"], json!("new"));
        }
    });
}

#[test]
fn claim_failure_after_enqueue_preserves_one_durable_visible_mutation() {
    block_on(async {
        let compatibility_storage = ClaimFailingStorage::new();
        assert_eq!(
            compatibility_storage.queue_diagnostics().await.unwrap(),
            cache_core::store::QueueDiagnostics::default(),
            "the compatibility default must be explicitly unavailable"
        );
        let mut engine = Engine::new(compatibility_storage);
        engine
            .write_query(
                None,
                QUERY,
                Some("Soup"),
                &query_vars(),
                &soup_page("Status", "todo"),
                None,
            )
            .await
            .unwrap();

        let result = engine
            .enqueue_optimistic_mutation(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000012",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 123,
                    identity_bindings: &[],
                },
                MutationClaimRequest {
                    owner: "runner".into(),
                    now_ms: 123,
                    lease_expires_at_ms: 1_123,
                },
            )
            .await
            .unwrap();

        assert_eq!(
            result.write_result.revision,
            engine.current_revision(),
            "the failed lease claim must not add a second revision"
        );
        assert!(matches!(
            result.initial_claim,
            InitialClaimOutcome::Failed(EngineError::Storage(ref error))
                if error.to_string() == "injected claim failure"
        ));
        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, result.transaction_id);
        assert_eq!(queued[0].mutation.attempt_count, 0);
        let data = match engine
            .read_query(None, QUERY, Some("Soup"), &query_vars())
            .await
            .unwrap()
        {
            ReadResult::Hit { data } => data,
            ReadResult::Miss => panic!("expected optimistic hit"),
        };
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("doing"));
    });
}

#[test]
fn reconciliation_failures_do_not_commit_or_publish_partial_state() {
    block_on(async {
        let (mut write_engine, _) = reconciliation_engine().await;
        write_engine.storage().fail_next_queue_load();
        let write_result = write_engine
            .write_query(
                None,
                QUERY,
                Some("Soup"),
                &query_vars(),
                &soup_page("Status (server)", "done"),
                None,
            )
            .await;
        assert!(matches!(
            write_result,
            Err(EngineError::Storage(ref error))
                if error.to_string() == "injected reconciliation queue load failure"
        ));
        assert_eq!(write_engine.current_revision().to_string(), "2");
        assert_unsettled(&mut write_engine).await;

        let (mut commit_engine, transaction) = reconciliation_engine().await;
        let claim = claim_reconciliation_head(&mut commit_engine).await;
        commit_engine.storage().fail_next_queue_load();
        let commit_result = commit_engine
            .commit_optimistic_write(
                transaction,
                claim,
                MUTATION,
                Some("SetEntityProperty"),
                &mutation_vars("done"),
                &mutation_response("Status (server)", "done"),
            )
            .await;
        assert!(matches!(
            commit_result,
            Err(EngineError::Storage(ref error))
                if error.to_string() == "injected reconciliation queue load failure"
        ));
        assert_eq!(commit_engine.current_revision().to_string(), "2");
        assert_unsettled(&mut commit_engine).await;

        let (mut rollback_engine, transaction) = reconciliation_engine().await;
        let claim = claim_reconciliation_head(&mut rollback_engine).await;
        rollback_engine.storage().fail_next_queue_load();
        let rollback_result = rollback_engine
            .rollback_optimistic_write(transaction, claim)
            .await;
        assert!(matches!(
            rollback_result,
            Err(EngineError::Storage(ref error))
                if error.to_string() == "injected reconciliation queue load failure"
        ));
        assert_eq!(rollback_engine.current_revision().to_string(), "2");
        assert_unsettled(&mut rollback_engine).await;
    });
}

async fn assert_unsettled(engine: &mut Engine<ClaimFailingStorage>) {
    assert_eq!(
        engine.storage().load_mutation_queue().await.unwrap().len(),
        1
    );
    let ReadResult::Hit { data } = engine
        .read_query(None, QUERY, Some("Soup"), &query_vars())
        .await
        .unwrap()
    else {
        panic!("expected the pending edit to remain visible")
    };
    assert_eq!(property_of(&data)["value"]["stringValue"], "doing");
    let record = engine
        .storage()
        .get_batch(&[EntityKey(PROPERTY_KEY.into())])
        .await
        .unwrap();
    let CacheValue::Object(value) = &record[0].as_ref().unwrap().fields["value"] else {
        panic!("expected the durable base")
    };
    assert_eq!(value["value"], CacheValue::String("todo".into()));
}

#[test]
fn claimed_success_atomically_commits_real_response() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        read_hit(&mut engine, Some(1)).await;
        let (transaction, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000013",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let (claimed_id, claim) = claim_head(&mut engine, "runner", 10).await;
        assert_eq!(claimed_id, transaction);

        let result = engine
            .commit_optimistic_write(
                transaction,
                claim,
                MUTATION,
                Some("SetEntityProperty"),
                &mutation_vars("doing"),
                &mutation_response("Status (server)", "done"),
            )
            .await
            .unwrap();
        assert!(result.changed.contains(&EntityKey(PROPERTY_KEY.into())));
        assert!(result.affected_ops.contains(&1));
        assert!(
            engine
                .storage()
                .load_mutation_queue()
                .await
                .unwrap()
                .is_empty()
        );
        assert_eq!(durable_value(&engine).await.as_deref(), Some("done"));

        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["displayName"], json!("Status (server)"));
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("done"));
    });
}

#[test]
fn retryable_failure_keeps_optimistic_layer_and_blocks_later_mutations() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let (first, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000014",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("a"),
                    data: &mutation_response("Status", "a"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let (second, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000015",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("b"),
                    data: &mutation_response("Status", "b"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        assert!(first < second);

        let (_, claim) = claim_head(&mut engine, "runner", 10).await;
        engine
            .defer_optimistic_write(first, claim, 100, "offline".into(), false)
            .await
            .unwrap();
        assert!(
            engine
                .claim_next_mutation(MutationClaimRequest {
                    owner: "runner".into(),
                    now_ms: 99,
                    lease_expires_at_ms: 200,
                })
                .await
                .unwrap()
                .is_none()
        );
        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap().len(),
            2
        );
    });
}

#[test]
fn permanent_failure_rolls_back_only_the_claimed_head() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let (first, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000016",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("a"),
                    data: &mutation_response("Status", "a"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000017",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("b"),
                    data: &mutation_response("Status", "b"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let (_, claim) = claim_head(&mut engine, "runner", 10).await;
        let result = engine
            .rollback_optimistic_write(first, claim)
            .await
            .unwrap();
        // The later layer masks the failed head, so the visible view is stable.
        assert!(result.affected_ops.is_empty());
        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap().len(),
            1
        );
    });
}

#[test]
fn stale_claim_cannot_settle_mutation() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let (transaction, _) = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000018",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let revision_before_stale_settlement = engine.current_revision();
        let error = engine
            .rollback_optimistic_write(
                transaction,
                MutationClaimToken {
                    owner: "wrong".into(),
                    generation: 1,
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(error, EngineError::StaleMutationClaim(id) if id == transaction));
        assert_eq!(engine.current_revision(), revision_before_stale_settlement);
        assert_eq!(
            engine.storage().load_mutation_queue().await.unwrap().len(),
            1
        );
    });
}

#[test]
fn pending_uuid_replacement_moves_to_tail_and_keeps_only_latest_layer() {
    block_on(async {
        const X: &str = "13e0b56d-772d-4cc6-920d-358de3235849";
        const Y: &str = "34736e0a-cd21-418b-9f34-67362bc213cd";
        let mut engine = engine_with_base("Status", "todo").await;
        let first = begin_value(&mut engine, X, "a", 1).await;
        let intervening = begin_value(&mut engine, Y, "c", 2).await;
        let replacement = begin_value(&mut engine, X, "b", 3).await;

        assert!(replacement > intervening && intervening > first);
        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(
            queued.iter().map(|row| row.id).collect::<Vec<_>>(),
            [intervening, replacement]
        );
        assert_eq!(
            queued.iter().map(|row| row.uuid).collect::<Vec<_>>(),
            [
                uuid::Uuid::parse_str(Y).unwrap(),
                uuid::Uuid::parse_str(X).unwrap(),
            ]
        );
        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
    });
}

#[test]
fn pending_uuid_replacement_keeps_the_first_enqueue_time() {
    block_on(async {
        const X: &str = "0f0b1a43-1d47-4a52-9b8f-3a1e2f6f7a01";
        const Y: &str = "0f0b1a43-1d47-4a52-9b8f-3a1e2f6f7a02";
        let mut engine = engine_with_base("Status", "todo").await;
        begin_value(&mut engine, X, "a", 100).await;
        begin_value(&mut engine, X, "b", 250).await;
        // A clock that moved backwards cannot make the replacement look newer.
        begin_value(&mut engine, Y, "c", 500).await;
        begin_value(&mut engine, Y, "d", 400).await;

        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(
            queued
                .iter()
                .map(|row| row.mutation.created_at_ms)
                .collect::<Vec<_>>(),
            [100, 400]
        );
        let inspected = engine.inspect_mutations().await.unwrap();
        assert_eq!(
            inspected
                .iter()
                .map(|item| item.enqueued_at_ms)
                .collect::<Vec<_>>(),
            [Some(100), Some(400)]
        );
        let wire = serde_json::to_value(&inspected[0]).unwrap();
        assert_eq!(wire["enqueuedAtMs"], json!(100));
    });
}

#[test]
fn active_uuid_replacement_keeps_its_own_enqueue_time() {
    block_on(async {
        const X: &str = "0f0b1a43-1d47-4a52-9b8f-3a1e2f6f7a03";
        let mut engine = engine_with_base("Status", "todo").await;
        begin_value(&mut engine, X, "a", 100).await;
        let (_, _) = claim_head(&mut engine, "runner", 110).await;
        begin_value(&mut engine, X, "b", 300).await;

        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert!(queued[0].superseded);
        assert_eq!(
            queued
                .iter()
                .map(|row| row.mutation.created_at_ms)
                .collect::<Vec<_>>(),
            [100, 300]
        );
    });
}

#[test]
fn enqueue_time_outside_the_javascript_safe_range_is_unknown() {
    block_on(async {
        const X: &str = "0f0b1a43-1d47-4a52-9b8f-3a1e2f6f7a04";
        let mut engine = engine_with_base("Status", "todo").await;
        begin_value(&mut engine, X, "a", 1 << 60).await;

        let inspected = engine.inspect_mutations().await.unwrap();
        assert_eq!(inspected[0].enqueued_at_ms, None);
        let wire = serde_json::to_value(&inspected[0]).unwrap();
        assert!(wire.get("enqueuedAtMs").is_none());
    });
}

#[test]
fn pending_replacement_restores_fields_omitted_by_the_new_intent() {
    block_on(async {
        const X: &str = "5470d1c4-e5d8-45d7-a165-afca1331954c";
        let mut engine = engine_with_base("Status", "todo").await;
        let variables = mutation_vars("a");
        let first_data = mutation_response("Transient", "a");
        engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: X,
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &variables,
                    data: &first_data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();
        let variables = mutation_vars("b");
        let replacement_data = json!({
            "setEntityProperty": {
                "id": "prop-1",
                "value": {
                    "__typename": "GraphqlStringPropertyValue",
                    "stringValue": "b"
                }
            }
        });
        engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: X,
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &variables,
                    data: &replacement_data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 2,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();

        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["displayName"], json!("Status"));
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
    });
}

#[test]
fn active_uuid_replacement_is_superseded_and_failed_attempt_is_discarded() {
    block_on(async {
        const X: &str = "6483ff81-262e-47cc-a56b-3c6bed971fbe";
        let mut engine = engine_with_base("Status", "todo").await;
        let active = begin_value(&mut engine, X, "a", 1).await;
        let claimed = engine
            .claim_next_mutation(MutationClaimRequest {
                owner: "runner".into(),
                now_ms: 10,
                lease_expires_at_ms: 20,
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(claimed.queued.id, active);
        let replacement = begin_value(&mut engine, X, "b", 11).await;

        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queued.len(), 2);
        assert!(queued[0].superseded);
        assert!(!queued[1].superseded);
        assert_eq!(queued[1].id, replacement);
        assert!(
            engine
                .claim_next_mutation(MutationClaimRequest {
                    owner: "other".into(),
                    now_ms: 12,
                    lease_expires_at_ms: 100,
                })
                .await
                .unwrap()
                .is_none()
        );

        let recovered = engine
            .claim_next_mutation(MutationClaimRequest {
                owner: "recovery".into(),
                now_ms: 20,
                lease_expires_at_ms: 100,
            })
            .await
            .unwrap()
            .unwrap();
        assert!(recovered.queued.superseded);
        assert!(!recovered.queued.requires_confirmation());
        let deferred = engine
            .defer_optimistic_write(
                active,
                MutationClaimToken {
                    owner: "recovery".into(),
                    generation: recovered.lease_generation,
                },
                500,
                "superseded".into(),
                false,
            )
            .await
            .unwrap();
        let DeferOptimisticWriteResult::DiscardedSuperseded(discarded) = deferred else {
            panic!("superseded attempt was retained")
        };
        assert_eq!(discarded.replacement_transaction_id, replacement);
        let queued = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, replacement);
        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
    });
}

#[test]
fn successful_superseded_attempt_commits_beneath_the_replacement_without_flicker() {
    block_on(async {
        const X: &str = "e1fe0a96-37f7-4534-a8fe-613bba700c13";
        let mut engine = engine_with_base("Status", "todo").await;
        let active = begin_value(&mut engine, X, "a", 1).await;
        let (claimed, claim) = claim_head(&mut engine, "runner", 10).await;
        assert_eq!(claimed, active);
        let replacement = begin_value(&mut engine, X, "b", 11).await;

        let outcome = engine
            .commit_optimistic_write_with_outcome(
                active,
                claim,
                MUTATION,
                Some("SetEntityProperty"),
                &mutation_vars("a"),
                &mutation_response("Status", "server-a"),
            )
            .await
            .unwrap();
        let CommitOptimisticWriteResult::CommittedSuperseded(outcome) = outcome else {
            panic!("stale response was reported as a current commit")
        };
        assert_eq!(outcome.replacement_transaction_id, replacement);

        let queue = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].id, replacement);
        let data = read_hit(&mut engine, None).await;
        assert_eq!(property_of(&data)["value"]["stringValue"], json!("b"));
        assert_eq!(durable_value(&engine).await.as_deref(), Some("server-a"));
    });
}

#[test]
fn invalid_uuid_is_rejected_before_queue_hydration() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        let variables = mutation_vars("doing");
        let data = mutation_response("Status", "doing");
        let queue_loads = engine.storage().mutation_queue_load_count();
        let error = engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "not-a-uuid",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &variables,
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap_err();
        assert!(matches!(error, EngineError::InvalidMutationUuid(_)));
        assert_eq!(engine.storage().mutation_queue_load_count(), queue_loads);
    });
}

#[test]
fn clear_and_identity_reset_drop_durable_queue() {
    block_on(async {
        let mut engine = engine_with_base("Status", "todo").await;
        engine
            .write_query(
                None,
                QUERY,
                Some("Soup"),
                &query_vars(),
                &soup_page("Status", "todo"),
                Some("user-1"),
            )
            .await
            .unwrap();
        engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: "00000000-0000-4000-8000-000000000019",
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &mutation_vars("doing"),
                    data: &mutation_response("Status", "doing"),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                    identity_bindings: &[],
                },
            )
            .await
            .unwrap();

        let reset = engine
            .write_query(
                None,
                QUERY,
                Some("Soup"),
                &query_vars(),
                &json!({
                    "user": {
                        "id": "user-2",
                        "soup": { "items": [], "nextCursor": null }
                    }
                }),
                Some("user-2"),
            )
            .await
            .unwrap();
        assert!(reset.reset);
        assert!(
            engine
                .storage()
                .load_mutation_queue()
                .await
                .unwrap()
                .is_empty()
        );

        engine.clear().await.unwrap();
        assert!(
            engine
                .storage()
                .load_mutation_queue()
                .await
                .unwrap()
                .is_empty()
        );
    });
}

#[test]
fn failed_base_read_leaves_the_write_s_hot_records_in_place() {
    block_on(async {
        let mut engine = Engine::new(ClaimFailingStorage::reconciliation_failing());
        let page = |limit: usize, name: &str| {
            json!({"user": {"id": "viewer", "soup": {"items": (0..limit).map(|index| json!({
                "__typename": "GraphqlSoupDocument", "id": format!("doc-{index}"),
                "properties": [{"id": format!("prop-{index}"), "displayName": name,
                    "value": {"__typename": "GraphqlStringPropertyValue", "stringValue": name}}],
            })).collect::<Vec<_>>(), "nextCursor": null}}})
        };
        let vars = |limit: usize| {
            json!({"input": {"limit": limit}})
                .as_object()
                .unwrap()
                .clone()
        };
        let (one, two) = (vars(1), vars(2));
        engine
            .write_query(None, QUERY, None, &one, &page(1, "before"), None)
            .await
            .unwrap();
        // The next write's base read fails on the record it has never seen.
        engine.storage().fail_next_get();
        assert!(
            engine
                .write_query(None, QUERY, None, &two, &page(2, "after"), None)
                .await
                .is_err()
        );
        let gets = engine.storage().inner.record_get_count();
        let ReadResult::Hit { data } = engine.read_query(None, QUERY, None, &one).await.unwrap()
        else {
            panic!("expected the first page");
        };
        assert_eq!(data, page(1, "before"));
        // Served from the hot tier, as before the failed write.
        assert_eq!(engine.storage().inner.record_get_count(), gets);
    });
}

fn named_page(names: &[&str]) -> Json {
    json!({"user": {"id": "viewer", "soup": {"items": names.iter().enumerate().map(|(index, name)| json!({
        "__typename": "GraphqlSoupDocument", "id": format!("doc-{index}"),
        "properties": [{"id": format!("prop-{index}"), "displayName": name,
            "value": {"__typename": "GraphqlStringPropertyValue", "stringValue": name}}],
    })).collect::<Vec<_>>(), "nextCursor": null}}})
}

fn soup_vars(limit: usize) -> serde_json::Map<String, Json> {
    json!({"input": {"limit": limit}})
        .as_object()
        .unwrap()
        .clone()
}

/// A write that changes no record but fails reading projection authority,
/// after taking its records out of the hot tier, puts them back.
#[test]
fn failed_projection_read_puts_the_write_s_hot_records_back() {
    block_on(async {
        let mut engine = Engine::new(ClaimFailingStorage::reconciliation_failing());
        let (vars, page) = (soup_vars(2), named_page(&["one", "two"]));
        engine
            .write_query(None, QUERY, None, &vars, &page, None)
            .await
            .unwrap();
        engine.storage().fail_next_projection_load();
        let projection = ProjectionMutation::Delete(
            predicate_index::RecordKey::new("GraphqlSoupDocument:doc-0").unwrap(),
        );
        assert!(
            engine
                .hydrate_query_with_projections(QUERY, None, &vars, &page, None, vec![projection])
                .await
                .is_err()
        );
        engine.storage().take_gets();
        let ReadResult::Hit { data } = engine.read_query(None, QUERY, None, &vars).await.unwrap()
        else {
            panic!("expected the page");
        };
        assert_eq!(data, page);
        assert_eq!(engine.storage().take_gets(), Vec::<String>::new());
    });
}

/// A staged write whose storage write fails puts its unchanged hot records
/// back and leaves its changed ones to storage, which still has their old
/// values. A record a read put back between the halves stays as it is.
#[test]
fn failed_staged_write_puts_unchanged_hot_records_back() {
    block_on(async {
        let mut engine = Engine::new(ClaimFailingStorage::reconciliation_failing());
        let (vars, before) = (soup_vars(3), named_page(&["one", "two", "three"]));
        engine
            .write_query(
                None,
                QUERY,
                None,
                &soup_vars(1),
                &named_page(&["one"]),
                None,
            )
            .await
            .unwrap();
        engine
            .write_query(None, QUERY, None, &vars, &before, None)
            .await
            .unwrap();
        // Only the third property changes.
        let after = named_page(&["one", "two", "changed"]);
        let staged = engine
            .stage_hydrate(
                NetworkWrite {
                    query: QUERY,
                    operation_name: None,
                    variables: &vars,
                    data: &after,
                    identity: None,
                },
                None,
                &[],
            )
            .await
            .unwrap()
            .expect("stageable");
        // A read between the halves takes the first page's records, which the
        // plan holds, from storage and puts them back in the hot tier.
        engine.storage().take_gets();
        let first = soup_vars(1);
        let ReadResult::Hit { data } = engine.read_query(None, QUERY, None, &first).await.unwrap()
        else {
            panic!("expected the first page");
        };
        assert_eq!(data, named_page(&["one"]));
        assert!(!engine.storage().take_gets().is_empty());
        assert!(engine.staged_hydrate_current(&staged));

        engine.storage().fail_next_put();
        assert!(
            engine
                .commit_staged_hydrate(staged, Vec::new())
                .await
                .is_err()
        );
        let ReadResult::Hit { data } = engine.read_query(None, QUERY, None, &vars).await.unwrap()
        else {
            panic!("expected the page");
        };
        assert_eq!(data, before);
        // Only the changed record comes from storage.
        let gets = engine.storage().take_gets();
        assert!(!gets.is_empty());
        assert!(gets.iter().all(|key| key.contains("prop-2")), "{gets:?}");
    });
}

/// Compare release builds on the same host. Keep queue depth fixed by rolling
/// back the head after each append. Both reads hit an unrelated warm record.
#[test]
#[ignore = "release timing; run with --ignored --nocapture"]
fn optimistic_queue_timing() {
    use cache_core::record_selection::RecordSelection;
    use std::time::Instant;

    block_on(async {
        let selection = RecordSelection::parse(
            cache_core::meta::bundled_schema_ref(),
            "fragment Flags on GraphqlProperty { id displayName }",
            "Flags",
        )
        .unwrap();
        let keys = [EntityKey::entity("GraphqlProperty", &["prop-1"])];
        for depth in [0, 1, 10, 100, 200, 1000] {
            let mut engine = engine_with_base("Status", "todo").await;
            let mut samples = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
            for i in 0..depth + 22 {
                let mut data = mutation_response("Status", "pending");
                data["setEntityProperty"]["id"] = json!(format!("queued-{i}"));
                let mut variables = mutation_vars("pending");
                variables["input"]["entityId"] = json!(format!("doc-queued-{i}"));
                let uuid = format!("00000000-0000-4000-8000-{i:012}");
                let input = BeginOptimisticWrite {
                    task_dependency_recipe: None,
                    client_metadata: None,
                    uuid: &uuid,
                    query: MUTATION,
                    operation_name: Some("SetEntityProperty"),
                    variables: &variables,
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: i,
                    identity_bindings: &[],
                };
                let start = Instant::now();
                engine.begin_optimistic_write(None, input).await.unwrap();
                let enqueue = start.elapsed();
                if i < depth {
                    continue;
                }
                let (head, token) = claim_head(&mut engine, "runner", i).await;
                let start = Instant::now();
                engine.rollback_optimistic_write(head, token).await.unwrap();
                let rollback = start.elapsed();
                let start = Instant::now();
                let page = read_hit(&mut engine, None).await;
                let query = start.elapsed();
                let start = Instant::now();
                let rows = engine
                    .read_records_by_keys(&selection, &keys)
                    .await
                    .unwrap();
                let keyed = start.elapsed();
                assert_eq!(property_of(&page)["displayName"], "Status");
                assert_eq!(rows[0].record["displayName"], "Status");
                if i > depth {
                    for (sample, time) in samples.iter_mut().zip([enqueue, rollback, query, keyed])
                    {
                        sample.push(time);
                    }
                }
            }
            let [enqueue, rollback, query, keyed] = samples.map(|mut times| {
                times.sort_unstable();
                times[times.len() / 2]
            });
            println!(
                "depth={depth} p50 enqueue={enqueue:?} rollback={rollback:?} query={query:?} keyed={keyed:?}"
            );
        }
    });
}
