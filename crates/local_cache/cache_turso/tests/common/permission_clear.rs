use cache_core::{
    engine::{Engine, authority::CacheAuthority},
    queue::{
        MutationClaimRequest, MutationRequest, NewQueuedMutation, OptimisticSource,
        PersistedOptimisticLayer, QueuedMutation, StoredMutation, decode_optimistic_source,
        encode_optimistic_source,
    },
    store::Storage,
    value::{CacheValue, EntityKey, Record},
};
use serde_json::json;

pub struct Expected {
    authority: CacheAuthority,
    queued: QueuedMutation,
}

/// The same storage contract runs natively and on OPFS, then after reopening.
pub async fn clear<S: Storage>(mut storage: S) -> (S, Expected) {
    let key = EntityKey("Thing:1".into());
    let record = Record {
        fields: [("value".into(), CacheValue::String("copied response".into()))].into(),
    };
    storage
        .put_batch(vec![(key.clone(), record.clone())])
        .await
        .unwrap();
    storage
        .enqueue_mutation(NewQueuedMutation {
            uuid: uuid::Uuid::new_v4(),
            mutation: StoredMutation::new(
                MutationRequest {
                    query: "mutation Rename { update { id value } }".into(),
                    operation_name: Some("Rename".into()),
                    variables_json: r#"{"value":"authored edit"}"#.into(),
                    identity: None,
                },
                1,
            ),
            optimistic: PersistedOptimisticLayer {
                optimistic_data_json: encode_optimistic_source(&OptimisticSource {
                    task_dependency_recipe: None,
                    client_metadata: Some(json!({"draftRevision": 4})),
                    identity_bindings: vec![],
                    mutation_data: json!({"update": {"id": "1", "value": "copied response"}}),
                    link_patches: vec![],
                    revalidations: vec![],
                    projection_mutations: vec![],
                    uncertain_calendar_event_keys: vec![],
                }),
                normalized_updates: [(key, record)].into(),
            },
        })
        .await
        .unwrap();
    let queued = storage
        .claim_next_mutation(MutationClaimRequest {
            owner: "sender".into(),
            now_ms: 10,
            lease_expires_at_ms: 100,
        })
        .await
        .unwrap()
        .unwrap()
        .queued;
    let mut engine = Engine::new(storage);
    let initial = engine.current_authority("profile").await.unwrap();
    let transition = engine
        .transition_authority(
            "profile",
            initial.generation,
            "team:denied".into(),
            true,
            |_, _| {},
        )
        .await
        .unwrap();
    assert!(transition.changed);
    let expected = Expected {
        authority: transition.authority,
        queued,
    };
    (verify(engine.into_storage(), &expected).await, expected)
}

pub async fn verify<S: Storage>(storage: S, expected: &Expected) -> S {
    let mut engine = Engine::new(storage);
    let authority = engine.current_authority("profile").await.unwrap();
    assert_eq!(authority, expected.authority);
    assert!(authority.ready);
    assert_eq!(authority.policy.as_deref(), Some("team:denied"));
    assert_eq!(
        engine
            .storage()
            .get_batch(&[EntityKey("Thing:1".into())])
            .await
            .unwrap(),
        [None]
    );
    let queue = engine.storage().load_mutation_queue().await.unwrap();
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].mutation, expected.queued.mutation);
    assert_eq!(queue[0].uuid, expected.queued.uuid);
    assert_eq!(queue[0].id, expected.queued.id);
    assert_eq!(queue[0].superseded, expected.queued.superseded);
    assert!(queue[0].optimistic.normalized_updates.is_empty());
    let source = decode_optimistic_source(&queue[0].optimistic.optimistic_data_json).unwrap();
    assert!(cache_core::schema_change::is_retired(&source));
    assert_eq!(source.client_metadata, Some(json!({"draftRevision": 4})));
    engine.into_storage()
}
