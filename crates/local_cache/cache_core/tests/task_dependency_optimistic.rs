//! Real-engine task recipes rebase across rejection, replacement, and retirement.

use cache_core::engine::{BeginOptimisticWrite, Engine, ReadResult};
use cache_core::queue::{MutationClaimRequest, MutationClaimToken, decode_optimistic_source};
use cache_core::store::{InMemoryStorage, Storage};
use cache_core::task_dependency::{TaskDependencyChange, TaskDependencyRecipe};
use pollster::block_on;
use serde_json::{Map, Value, json};

fn application_engine(storage: InMemoryStorage) -> Engine<InMemoryStorage> {
    Engine::new(storage).with_optimistic_replay(soup_filter_cache_adapter::task_dependency::replay)
}
const DEPENDS: &str = "00000001-0000-0000-0000-000000000007";
const BLOCKING: &str = "00000001-0000-0000-0000-000000000017";
const STATUS: &str = "00000001-0000-0000-0000-000000000002";
const COMPLETED: &str = "00000001-0000-0000-0002-000000000004";
const CANCELED: &str = "00000001-0000-0000-0002-000000000005";
const MUTATION: &str = concat!(
    include_str!(
        "../../../../apps/web/src/lib/service-clients/service-storage/graphql/task-dependencies.graphql"
    ),
    r#"fragment SoupPropertyFields on GraphqlProperty {
        id propertyDefinitionId value { __typename
            ... on GraphqlEntityReferencePropertyValue { references { entityId entityType } }
            ... on GraphqlSelectOptionPropertyValue { optionIds }
        }
    }"#
);
// Retained caches lack policy metadata selected by the current mutation document.
const QUERY: &str = r#"query Tasks($input: SoupInput!) {
 user { id soup(input: $input) { items { __typename id ... on GraphqlSoupDocument {
 taskDependencies { __typename id isBlocked visibleBlockerIds openBlockerIds properties { id propertyDefinitionId value { __typename
 ... on GraphqlEntityReferencePropertyValue { references { entityId entityType } }
 ... on GraphqlSelectOptionPropertyValue { optionIds } } } }
 } } } }
}"#;

fn property(id: &str, definition: &str, targets: &[&str]) -> Value {
    json!({"id":id,"propertyDefinitionId":definition,"value":if targets.is_empty() { Value::Null } else { json!({
        "__typename":"GraphqlEntityReferencePropertyValue", "references":targets.iter().map(|id| json!({"entityId":id,"entityType":"TASK"})).collect::<Vec<_>>()
    }) }})
}

fn state(id: &str, blockers: &[&str], dependents: &[&str]) -> Value {
    json!({"__typename":"GraphqlSoupDocument","id":id,"taskDependencies":{
        "__typename":"GraphqlTaskDependencyState","id":id,"isBlocked":!blockers.is_empty(),"openBlockerIds":blockers,"visibleBlockerIds":blockers,
        "properties":[property(&format!("{id}-depends"), DEPENDS, blockers), property(&format!("{id}-blocking"), BLOCKING, dependents)]
    }})
}

fn variables() -> Map<String, Value> {
    json!({"input":{}}).as_object().unwrap().clone()
}

async fn seed(engine: &mut Engine<InMemoryStorage>, items: Vec<Value>) {
    engine
        .write_query(
            None,
            QUERY,
            Some("Tasks"),
            &variables(),
            &json!({"user":{"id":"viewer","soup":{"items":items}}}),
            None,
        )
        .await
        .unwrap();
}

async fn assign(
    engine: &mut Engine<InMemoryStorage>,
    task: &str,
    uuid: &str,
    property: Value,
    change: TaskDependencyChange,
) -> u64 {
    assign_with(engine, MUTATION, task, uuid, property, change).await
}

async fn assign_with(
    engine: &mut Engine<InMemoryStorage>,
    mutation: &str,
    task: &str,
    uuid: &str,
    property: Value,
    change: TaskDependencyChange,
) -> u64 {
    engine
        .begin_optimistic_write(
            None,
            BeginOptimisticWrite {
                task_dependency_recipe: Some(&TaskDependencyRecipe {
                    task_id: task.into(),
                    change,
                }),
                client_metadata: None,
                identity_bindings: &[],
                uuid,
                query: mutation,
                operation_name: Some("SetTaskProperty"),
                variables: &variables(),
                data: &json!({"setTaskProperty":{"property":property}}),
                link_patches: &[],
                revalidations: &[],
                created_at_ms: 0,
            },
        )
        .await
        .unwrap()
        .0
}

async fn tasks(engine: &mut Engine<InMemoryStorage>) -> Vec<Value> {
    let ReadResult::Hit { data } = engine
        .read_query(None, QUERY, Some("Tasks"), &variables())
        .await
        .unwrap()
    else {
        panic!("tasks remain readable")
    };
    data["user"]["soup"]["items"].as_array().unwrap().clone()
}

async fn reject(engine: &mut Engine<InMemoryStorage>, id: u64) {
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
            id,
            MutationClaimToken {
                owner: "test".into(),
                generation: claim.lease_generation,
            },
        )
        .await
        .unwrap();
}

fn links(task: &Value, definition: &str) -> Vec<String> {
    let property = task["taskDependencies"]["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|property| property["propertyDefinitionId"] == definition)
        .unwrap();
    property["value"]["references"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reference| reference["entityId"].as_str().unwrap().into())
        .collect()
}

#[test]
fn queued_dependency_deltas_preserve_teammate_links_without_cached_policy() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        seed(
            &mut engine,
            vec![
                state("a", &["b"], &[]),
                state("b", &[], &["a"]),
                state("x", &[], &[]),
                state("y", &[], &[]),
            ],
        )
        .await;
        let id = assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &["b", "x"]),
            TaskDependencyChange::DependsOnDelta {
                add_ids: vec!["x".into()],
                remove_ids: vec![],
            },
        )
        .await;
        seed(
            &mut engine,
            vec![
                state("a", &["b", "y"], &[]),
                state("b", &[], &["a"]),
                state("x", &[], &[]),
                state("y", &[], &["a"]),
            ],
        )
        .await;
        for reload in [false, true] {
            if reload {
                engine = application_engine(engine.into_storage());
            }
            let rows = tasks(&mut engine).await;
            let a = rows.iter().find(|row| row["id"] == "a").unwrap();
            assert_eq!(links(a, DEPENDS), vec!["b", "x", "y"]);
            assert_eq!(
                links(rows.iter().find(|row| row["id"] == "x").unwrap(), BLOCKING),
                vec!["a"]
            );
        }
        reject(&mut engine, id).await;
        let rows = tasks(&mut engine).await;
        assert_eq!(
            links(rows.iter().find(|row| row["id"] == "a").unwrap(), DEPENDS),
            vec!["b", "y"]
        );
        assert_eq!(
            links(rows.iter().find(|row| row["id"] == "x").unwrap(), BLOCKING),
            Vec::<String>::new()
        );
    });
}

#[test]
fn overlapping_rejection_rebases_immediately_and_after_engine_replacement() {
    block_on(async {
        for reload in [false, true] {
            let mut engine = application_engine(InMemoryStorage::new());
            seed(
                &mut engine,
                vec![
                    state("a", &[], &[]),
                    state("b", &[], &[]),
                    state("c", &[], &[]),
                ],
            )
            .await;
            let a = assign(
                &mut engine,
                "a",
                "11111111-1111-4111-8111-111111111111",
                property("a-depends", DEPENDS, &["b"]),
                TaskDependencyChange::DependsOn {
                    target_ids: vec!["b".into()],
                },
            )
            .await;
            assign(
                &mut engine,
                "c",
                "22222222-2222-4222-8222-222222222222",
                property("c-depends", DEPENDS, &["b"]),
                TaskDependencyChange::DependsOn {
                    target_ids: vec!["b".into()],
                },
            )
            .await;
            assert_eq!(
                links(&tasks(&mut engine).await[1], BLOCKING),
                vec!["a", "c"]
            );
            let queue = engine.storage().load_mutation_queue().await.unwrap();
            let source =
                decode_optimistic_source(&queue[1].optimistic.optimistic_data_json).unwrap();
            assert!(
                source.mutation_data["setTaskProperty"]
                    .get("tasks")
                    .is_none()
            );
            if reload {
                engine = application_engine(engine.into_storage());
            }
            reject(&mut engine, a).await;
            let visible = tasks(&mut engine).await;
            assert_eq!(links(&visible[1], BLOCKING), vec!["c"]);
            assert_eq!(visible[0]["taskDependencies"]["isBlocked"], false);
            assert_eq!(visible[2]["taskDependencies"]["isBlocked"], true);
            assert_eq!(visible[2]["taskDependencies"]["openBlockerIds"], json!([]));
        }
    });
}

#[test]
fn committed_base_changes_rebase_pending_reciprocal_assignments() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        seed(
            &mut engine,
            vec![
                state("a", &[], &[]),
                state("b", &[], &[]),
                state("c", &[], &[]),
            ],
        )
        .await;
        let a = assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &["b"]),
            TaskDependencyChange::DependsOn {
                target_ids: vec!["b".into()],
            },
        )
        .await;
        assign(
            &mut engine,
            "c",
            "22222222-2222-4222-8222-222222222222",
            property("c-depends", DEPENDS, &["b"]),
            TaskDependencyChange::DependsOn {
                target_ids: vec!["b".into()],
            },
        )
        .await;
        seed(
            &mut engine,
            vec![
                state("a", &[], &[]),
                state("b", &[], &["d"]),
                state("c", &[], &[]),
            ],
        )
        .await;
        assert_eq!(
            links(&tasks(&mut engine).await[1], BLOCKING),
            vec!["d", "a", "c"]
        );
        reject(&mut engine, a).await;
        assert_eq!(
            links(&tasks(&mut engine).await[1], BLOCKING),
            vec!["d", "c"]
        );
        let mut engine = application_engine(engine.into_storage());
        assert_eq!(
            links(&tasks(&mut engine).await[1], BLOCKING),
            vec!["d", "c"]
        );
    });
}

#[test]
fn removing_a_dependency_reads_old_membership_before_normalizing_the_property() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        seed(
            &mut engine,
            vec![state("a", &["b"], &[]), state("b", &[], &["a"])],
        )
        .await;
        let id = assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &[]),
            TaskDependencyChange::DependsOn { target_ids: vec![] },
        )
        .await;
        let visible = tasks(&mut engine).await;
        assert!(links(&visible[1], BLOCKING).is_empty());
        assert_eq!(visible[0]["taskDependencies"]["isBlocked"], false);
        reject(&mut engine, id).await;
        assert_eq!(links(&tasks(&mut engine).await[1], BLOCKING), vec!["a"]);
    });
}

#[test]
fn completion_and_reopen_recompute_dependent_blocked_facts() {
    block_on(async {
        for (closed_id, complete) in [
            (COMPLETED, true),
            (COMPLETED, false),
            (CANCELED, true),
            (CANCELED, false),
        ] {
            let mut engine = application_engine(InMemoryStorage::new());
            let mut blocker = state("b", &[], &["a"]);
            let mut dependent = state("a", &["b"], &[]);
            if !complete {
                blocker["taskDependencies"]["properties"].as_array_mut().unwrap().push(json!({
                    "id":"b-status","propertyDefinitionId":STATUS,"value":{"__typename":"GraphqlSelectOptionPropertyValue","optionIds":[closed_id]}
                }));
                dependent["taskDependencies"]["isBlocked"] = json!(false);
                dependent["taskDependencies"]["openBlockerIds"] = json!([]);
            }
            let original = vec![dependent, blocker];
            seed(&mut engine, original.clone()).await;
            let options = if complete {
                vec![closed_id.to_owned()]
            } else {
                vec![]
            };
            let id = assign(&mut engine, "b", "11111111-1111-4111-8111-111111111111",
                json!({"id":"b-status","propertyDefinitionId":STATUS,"value":{"__typename":"GraphqlSelectOptionPropertyValue","optionIds":options}}),
                TaskDependencyChange::Status { option_ids: options }).await;
            assert_eq!(
                tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
                !complete
            );
            let mut engine = application_engine(engine.into_storage());
            assert_eq!(
                tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
                !complete
            );
            reject(&mut engine, id).await;
            assert_eq!(tasks(&mut engine).await, original);
        }
    });
}

#[test]
fn a_custom_status_closes_by_the_group_its_value_carries() {
    block_on(async {
        let mutation = MUTATION.replace(
            "{ optionIds }",
            "{ optionIds selectedOptions { id group } }",
        );
        let custom = "00000000-0000-4000-8000-00000000d0e5";
        for (group, blocked) in [("completed", false), ("canceled", false), ("started", true)] {
            let mut engine = application_engine(InMemoryStorage::new());
            seed(
                &mut engine,
                vec![state("a", &["b"], &[]), state("b", &[], &["a"])],
            )
            .await;
            assign_with(
                &mut engine,
                &mutation,
                "b",
                "22222222-2222-4222-8222-222222222222",
                json!({"id":"b-status","propertyDefinitionId":STATUS,"value":{
                    "__typename":"GraphqlSelectOptionPropertyValue","optionIds":[custom],
                    "selectedOptions":[{"id":custom,"group":group}]
                }}),
                TaskDependencyChange::Status {
                    option_ids: vec![custom.into()],
                },
            )
            .await;
            assert_eq!(
                tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
                blocked,
                "{group}"
            );
        }
    });
}

#[test]
fn retirement_drops_recipes_durably_without_dropping_commands() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        let original = vec![state("a", &[], &[]), state("b", &[], &[])];
        seed(&mut engine, original.clone()).await;
        assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &["b"]),
            TaskDependencyChange::DependsOn {
                target_ids: vec!["b".into()],
            },
        )
        .await;
        let authority = engine.current_authority("profile").await.unwrap();
        engine
            .transition_authority(
                "profile",
                authority.generation,
                "denied".into(),
                true,
                |_, _| {},
            )
            .await
            .unwrap();
        let mut engine = application_engine(engine.into_storage());
        seed(&mut engine, original.clone()).await;
        assert_eq!(tasks(&mut engine).await, original);
        let queue = engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(queue.len(), 1);
        assert!(
            decode_optimistic_source(&queue[0].optimistic.optimistic_data_json)
                .unwrap()
                .task_dependency_recipe
                .is_none()
        );
    });
}

fn assignment_link(task: &str, assignment: &str) -> cache_core::link_patch::OptimisticLinkPatch {
    use cache_core::link_patch::{LinkOperation, LinkPathSegment, OptimisticLinkPatch, RecordRoot};
    use cache_core::value::EntityKey;
    OptimisticLinkPatch {
        query: "fragment Parent on GraphqlSoupDocument { properties { id propertyDefinitionId } }"
            .into(),
        record_root: Some(RecordRoot {
            fragment_name: "Parent".into(),
            entity_key: EntityKey::entity("GraphqlSoupDocument", &[task]),
        }),
        operation_name: None,
        variables_json: "{}".into(),
        path: vec![LinkPathSegment::Field {
            field: "properties".into(),
        }],
        operation: LinkOperation::UpsertByField {
            entity_key: EntityKey::entity("GraphqlProperty", &[assignment]),
            where_field: "propertyDefinitionId".into(),
            equals: json!(DEPENDS),
        },
    }
}

#[test]
fn missing_task_root_keeps_assignment_link_without_inventing_reciprocals() {
    block_on(async {
        use cache_core::value::EntityKey;
        let mut engine = application_engine(InMemoryStorage::new());
        seed(&mut engine, vec![state("b", &[], &[])]).await;
        let id = engine.begin_optimistic_write(None, BeginOptimisticWrite {
            task_dependency_recipe: Some(&TaskDependencyRecipe {
                task_id: "a".into(),
                change: TaskDependencyChange::DependsOn { target_ids: vec!["b".into()] },
            }),
            client_metadata: None,
            identity_bindings: &[],
            uuid: "11111111-1111-4111-8111-111111111111",
            query: MUTATION,
            operation_name: Some("SetTaskProperty"),
            variables: &variables(),
            data: &json!({"setTaskProperty":{"property":property("local", DEPENDS, &["b"])}}),
            link_patches: &[assignment_link("a", "local")],
            revalidations: &[],
            created_at_ms: 0,
        }).await.unwrap().0;
        let mut engine = application_engine(engine.into_storage());
        assert!(links(&tasks(&mut engine).await[0], BLOCKING).is_empty());
        assert_eq!(
            engine
                .storage()
                .get_batch(&[EntityKey::entity("GraphqlTaskDependencyState", &["a"])])
                .await
                .unwrap(),
            vec![None]
        );
        let queue = engine.storage().load_mutation_queue().await.unwrap();
        let source = decode_optimistic_source(&queue[0].optimistic.optimistic_data_json).unwrap();
        assert_eq!(source.link_patches, vec![assignment_link("a", "local")]);
        let parent_query = "{ user { id soup(input: {}) { items { __typename id ... on GraphqlSoupDocument { properties { id propertyDefinitionId } } } } } }";
        engine.write_query(None, parent_query, None, &Map::new(), &json!({"user":{"id":"viewer","soup":{"items":[{"__typename":"GraphqlSoupDocument","id":"a","properties":[]}]}}}), None).await.unwrap();
        let ReadResult::Hit { data } = engine
            .read_query(None, parent_query, None, &Map::new())
            .await
            .unwrap()
        else {
            panic!("late parent remains readable")
        };
        assert_eq!(
            data["user"]["soup"]["items"][0]["properties"][0]["id"],
            "local"
        );
        reject(&mut engine, id).await;
        let ReadResult::Hit { data } = engine
            .read_query(None, parent_query, None, &Map::new())
            .await
            .unwrap()
        else {
            panic!("rollback preserves parent")
        };
        assert_eq!(data["user"]["soup"]["items"][0]["properties"], json!([]));
    });
}

#[test]
fn assignment_links_follow_authored_then_canonical_assignment_ids() {
    block_on(async {
        use cache_core::identity::IdentityBinding;
        use cache_core::value::EntityKey;
        let mut engine = application_engine(InMemoryStorage::new());
        seed(
            &mut engine,
            vec![state("a", &[], &[]), state("b", &[], &[])],
        )
        .await;
        let parent_query = "{ user { id soup(input: {}) { items { __typename id ... on GraphqlSoupDocument { properties { id propertyDefinitionId } } } } } }";
        engine.write_query(None, parent_query, None, &Map::new(), &json!({"user":{"id":"viewer","soup":{"items":[{"__typename":"GraphqlSoupDocument","id":"a","properties":[property("a-depends", DEPENDS, &[])]}]}}}), None).await.unwrap();
        let id = engine.begin_optimistic_write(None, BeginOptimisticWrite {
            task_dependency_recipe: Some(&TaskDependencyRecipe {
                task_id: "a".into(),
                change: TaskDependencyChange::DependsOn { target_ids: vec!["b".into()] },
            }),
            client_metadata: None,
            identity_bindings: &[IdentityBinding {
                local_key: EntityKey::entity("GraphqlProperty", &["local"]),
                response_path: vec!["setTaskProperty".into(), "property".into()],
                delete_record: false,
                reference_fields: vec![],
                revalidation_variables: vec![],
            }],
            uuid: "11111111-1111-4111-8111-111111111111",
            query: MUTATION,
            operation_name: Some("SetTaskProperty"),
            variables: &variables(),
            data: &json!({"setTaskProperty":{"property":property("local", DEPENDS, &["b"])}}),
            link_patches: &[assignment_link("a", "local")],
            revalidations: &[],
            created_at_ms: 0,
        }).await.unwrap().0;
        let ReadResult::Hit { data } = engine
            .read_query(None, parent_query, None, &Map::new())
            .await
            .unwrap()
        else {
            panic!("parent remains readable")
        };
        assert_eq!(
            data["user"]["soup"]["items"][0]["properties"][0]["id"],
            "local"
        );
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
            .commit_optimistic_write(
                id,
                MutationClaimToken {
                    owner: "test".into(),
                    generation: claim.lease_generation,
                },
                MUTATION,
                Some("SetTaskProperty"),
                &variables(),
                &json!({"setTaskProperty":{
                    "property":property("canonical", DEPENDS, &["b"]),
                    "tasks":[
                        {"__typename":"GraphqlTaskDependencyState","id":"a","isBlocked":true,"openBlockerIds":["b"],"visibleBlockerIds":["b"],"properties":[property("canonical", DEPENDS, &["b"]), property("a-blocking", BLOCKING, &[])]},
                        state("b", &[], &["a"])["taskDependencies"].clone()
                    ]
                }}),
            )
            .await
            .unwrap();
        let mut engine = application_engine(engine.into_storage());
        let ReadResult::Hit { data } = engine
            .read_query(None, parent_query, None, &Map::new())
            .await
            .unwrap()
        else {
            panic!("parent remains readable after settlement")
        };
        assert_eq!(
            data["user"]["soup"]["items"][0]["properties"][0]["id"],
            "canonical"
        );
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
fn generation_retirement_discards_recipes_at_enqueue_and_settlement() {
    block_on(async {
        use cache_core::engine::authority::OptimisticEffects;
        use cache_core::engine::{InitialClaimOutcome, NetworkWrite};
        use cache_core::link_patch::QueryRevalidation;
        for stale_enqueue in [false, true] {
            let mut engine = application_engine(InMemoryStorage::new());
            let original = vec![state("a", &[], &[]), state("b", &[], &[])];
            seed(&mut engine, original.clone()).await;
            let authority = engine.current_authority("profile").await.unwrap();
            let next = engine
                .transition_authority(
                    "profile",
                    authority.generation,
                    "allowed".into(),
                    false,
                    |_, _| {},
                )
                .await
                .unwrap();
            let next = next.authority;
            let repair = QueryRevalidation {
                query: QUERY.into(),
                operation_name: Some("Tasks".into()),
                variables_json: serde_json::to_string(&variables()).unwrap(),
                only_on_link_failure: true,
            };
            let queued = engine.enqueue_optimistic_mutation_in_generation(None, BeginOptimisticWrite {
                task_dependency_recipe: Some(&TaskDependencyRecipe {
                    task_id: "a".into(),
                    change: TaskDependencyChange::DependsOn { target_ids: vec!["b".into()] },
                }),
                client_metadata: Some(&json!({"authored":"keep"})),
                identity_bindings: &[],
                uuid: "11111111-1111-4111-8111-111111111111",
                query: MUTATION,
                operation_name: Some("SetTaskProperty"),
                variables: &variables(),
                data: &json!({"setTaskProperty":{"property":property("a-depends", DEPENDS, &["b"])}}),
                link_patches: &[],
                revalidations: std::slice::from_ref(&repair),
                created_at_ms: 0,
            }, MutationClaimRequest { owner: "test".into(), now_ms: 1, lease_expires_at_ms: 100 }, OptimisticEffects::default(), Some(if stale_enqueue { uuid::Uuid::nil() } else { next.generation })).await.unwrap();
            if !stale_enqueue {
                assert_eq!(links(&tasks(&mut engine).await[1], BLOCKING), vec!["a"]);
            }
            engine
                .transition_authority("profile", next.generation, "denied".into(), true, |_, _| {})
                .await
                .unwrap();
            let mut engine = application_engine(engine.into_storage());
            seed(&mut engine, original.clone()).await;
            assert_eq!(tasks(&mut engine).await, original);
            let queue = engine.storage().load_mutation_queue().await.unwrap();
            assert_eq!(queue.len(), 1);
            let source =
                decode_optimistic_source(&queue[0].optimistic.optimistic_data_json).unwrap();
            assert!(source.task_dependency_recipe.is_none());
            assert_eq!(source.mutation_data, json!({}));
            assert_eq!(source.revalidations, vec![repair]);
            assert_eq!(source.client_metadata, Some(json!({"authored":"keep"})));
            let InitialClaimOutcome::Claimed(claim) = queued.initial_claim else {
                panic!("command is claimed")
            };
            engine.commit_optimistic_write_in_generation(queued.transaction_id, MutationClaimToken { owner: "test".into(), generation: claim.lease_generation }, NetworkWrite {
                query: MUTATION, operation_name: Some("SetTaskProperty"), variables: &variables(),
                data: &json!({"setTaskProperty":{"property":property("a-depends", DEPENDS, &["b"]),"tasks":[state("a", &["b"], &[])["taskDependencies"].clone(), state("b", &[], &["a"])["taskDependencies"].clone()]}}),
                identity: None,
            }, Vec::new(), Some(authority.generation)).await.unwrap();
            let mut engine = application_engine(engine.into_storage());
            assert_eq!(tasks(&mut engine).await, original);
            assert!(
                engine
                    .storage()
                    .load_mutation_queue()
                    .await
                    .unwrap()
                    .is_empty()
            );
        }
    });
}

#[test]
fn mixed_private_prerequisites_prevent_optimistic_unblock_despite_cached_private_status() {
    block_on(async {
        for private_completed in [false, true] {
            let mut engine = application_engine(InMemoryStorage::new());
            let mut a = state("a", &["b", "private"], &[]);
            a["taskDependencies"]["visibleBlockerIds"] = json!(["b"]);
            a["taskDependencies"]["openBlockerIds"] = json!(["b"]);
            let mut private = state("private", &[], &["a"]);
            if private_completed {
                private["taskDependencies"]["properties"].as_array_mut().unwrap().push(json!({
                    "id":"private-status","propertyDefinitionId":STATUS,
                    "value":{"__typename":"GraphqlSelectOptionPropertyValue","optionIds":[COMPLETED]}
                }));
            }
            seed(
                &mut engine,
                vec![a.clone(), state("b", &[], &["a"]), private],
            )
            .await;
            let id = assign(&mut engine, "b", "11111111-1111-4111-8111-111111111111",
                json!({"id":"b-status","propertyDefinitionId":STATUS,"value":{"__typename":"GraphqlSelectOptionPropertyValue","optionIds":[COMPLETED]}}),
                TaskDependencyChange::Status { option_ids: vec![COMPLETED.into()] }).await;
            for reload in [false, true] {
                if reload {
                    engine = application_engine(engine.into_storage());
                }
                let tasks = tasks(&mut engine).await;
                assert_eq!(tasks[0]["taskDependencies"]["isBlocked"], true);
                assert_eq!(tasks[0]["taskDependencies"]["openBlockerIds"], json!([]));
                assert_eq!(
                    tasks[0]["taskDependencies"]["visibleBlockerIds"],
                    json!(["b"])
                );
            }
            reject(&mut engine, id).await;
            assert_eq!(tasks(&mut engine).await[0], a);
        }
    });
}

#[test]
fn removing_and_readding_a_denied_blocker_never_turns_cached_presence_into_authorization() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        let mut a = state("a", &["b"], &[]);
        a["taskDependencies"]["visibleBlockerIds"] = json!([]);
        a["taskDependencies"]["openBlockerIds"] = json!([]);
        seed(&mut engine, vec![a, state("b", &[], &["a"])]).await;
        let remove = assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &[]),
            TaskDependencyChange::DependsOn { target_ids: vec![] },
        )
        .await;
        assign(
            &mut engine,
            "a",
            "22222222-2222-4222-8222-222222222222",
            property("a-depends", DEPENDS, &["b"]),
            TaskDependencyChange::DependsOn {
                target_ids: vec!["b".into()],
            },
        )
        .await;
        let mut engine = application_engine(engine.into_storage());
        for rollback in [false, true] {
            if rollback {
                reject(&mut engine, remove).await;
            }
            let tasks = tasks(&mut engine).await;
            assert_eq!(tasks[0]["taskDependencies"]["isBlocked"], true);
            assert_eq!(tasks[0]["taskDependencies"]["openBlockerIds"], json!([]));
            assert_eq!(tasks[0]["taskDependencies"]["visibleBlockerIds"], json!([]));
        }
    });
}

#[test]
fn canonical_completion_or_deletion_facts_survive_unrelated_replay_and_stale_blocker_records() {
    block_on(async {
        for visible in [json!([]), json!(["b"])] {
            let mut engine = application_engine(InMemoryStorage::new());
            let mut a = state("a", &["b"], &[]);
            a["taskDependencies"]["visibleBlockerIds"] = visible;
            a["taskDependencies"]["openBlockerIds"] = json!([]);
            a["taskDependencies"]["isBlocked"] = json!(false);
            // B's cached unset status is stale after completion or deletion.
            seed(&mut engine, vec![a.clone(), state("b", &[], &["a"])]).await;
            assign(&mut engine, "a", "11111111-1111-4111-8111-111111111111",
                json!({"id":"a-status","propertyDefinitionId":STATUS,"value":{"__typename":"GraphqlSelectOptionPropertyValue","optionIds":[]}}),
                TaskDependencyChange::Status { option_ids: vec![] }).await;
            let mut engine = application_engine(engine.into_storage());
            assert_eq!(
                tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
                false
            );
            a["taskDependencies"]["isBlocked"] = json!(true);
            if a["taskDependencies"]["visibleBlockerIds"] == json!(["b"]) {
                a["taskDependencies"]["openBlockerIds"] = json!(["b"]);
            }
            seed(&mut engine, vec![a]).await;
            assert_eq!(
                tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
                true
            );
        }
    });
}

#[test]
fn unreadable_prerequisites_remain_conservative_until_all_are_removed() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        let mut a = state("a", &["private", "other"], &[]);
        a["taskDependencies"]["visibleBlockerIds"] = json!([]);
        a["taskDependencies"]["openBlockerIds"] = json!([]);
        seed(&mut engine, vec![a]).await;
        assign(
            &mut engine,
            "a",
            "11111111-1111-4111-8111-111111111111",
            property("a-depends", DEPENDS, &["other"]),
            TaskDependencyChange::DependsOn {
                target_ids: vec!["other".into()],
            },
        )
        .await;
        assert_eq!(
            tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
            true
        );
        assign(
            &mut engine,
            "a",
            "22222222-2222-4222-8222-222222222222",
            property("a-depends", DEPENDS, &[]),
            TaskDependencyChange::DependsOn { target_ids: vec![] },
        )
        .await;
        assert_eq!(
            tasks(&mut engine).await[0]["taskDependencies"]["isBlocked"],
            false
        );
    });
}

#[test]
fn one_hop_repair_updates_the_same_canonical_states_as_direct_reads() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        seed(
            &mut engine,
            vec![state("a", &[], &["b"]), state("b", &["a"], &[])],
        )
        .await;
        let mut a = state("a", &[], &["b"]);
        a["taskDependencies"]["completionPolicyEnabled"] = json!(false);
        let mut b = state("b", &["a"], &[])["taskDependencies"].clone();
        b["completionPolicyEnabled"] = json!(false);
        b["isBlocked"] = json!(false);
        b["openBlockerIds"] = json!([]);
        engine
            .write_query(
                None,
                MUTATION,
                Some("RepairTaskDependencies"),
                &variables(),
                &json!({"user":{"id":"viewer","soupEntity":{
                    "__typename":"GraphqlSoupDocument","id":"a",
                    "taskDependencies":a["taskDependencies"],"dependentTasks":[b]
                }}}),
                None,
            )
            .await
            .unwrap();
        let cached = tasks(&mut engine).await;
        assert_eq!(cached[1]["taskDependencies"]["isBlocked"], false);
        assert_eq!(cached[1]["taskDependencies"]["openBlockerIds"], json!([]));

        // A direct read updates the state reached through the document's one-hop edge.
        seed(&mut engine, vec![state("b", &["a"], &[])]).await;
        let ReadResult::Hit { data } = engine
            .read_query(None, MUTATION, Some("RepairTaskDependencies"), &variables())
            .await
            .unwrap()
        else {
            panic!("repair remains readable")
        };
        assert_eq!(
            data["user"]["soupEntity"]["dependentTasks"][0]["isBlocked"],
            true
        );
        assert_eq!(data["user"]["soupEntity"]["dependentTasks"][0]["id"], "b");
    });
}

#[test]
fn retained_graph_replays_without_new_advisory_fields() {
    block_on(async {
        let mut engine = application_engine(InMemoryStorage::new());
        let schema = cache_core::meta::Schema::from_sdl(&format!(
            "{}\nextend type GraphqlTaskDependencyState {{ advisoryPolicy: Boolean! }}",
            cache_core::meta::BUNDLED_SCHEMA_SDL
        ))
        .unwrap();
        engine.install_schema(&schema).unwrap();
        seed(
            &mut engine,
            vec![state("a", &[], &[]), state("b", &[], &[])],
        )
        .await;
        let mutation = MUTATION.replace("  isBlocked\n", "  isBlocked\n  advisoryPolicy\n");
        engine
            .begin_optimistic_write(
                None,
                BeginOptimisticWrite {
                    task_dependency_recipe: Some(&TaskDependencyRecipe {
                        task_id: "a".into(),
                        change: TaskDependencyChange::DependsOnDelta {
                            add_ids: vec!["b".into()],
                            remove_ids: vec![],
                        },
                    }),
                    client_metadata: None,
                    identity_bindings: &[],
                    uuid: "11111111-1111-4111-8111-111111111111",
                    query: &mutation,
                    operation_name: Some("SetTaskProperty"),
                    variables: &variables(),
                    data: &json!({"setTaskProperty":{"property":property("a-depends", DEPENDS, &["b"])}}),
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 0,
                },
            )
            .await
            .unwrap();
        let values = tasks(&mut engine).await;
        assert_eq!(links(&values[0], DEPENDS), vec!["b"]);
        assert_eq!(links(&values[1], BLOCKING), vec!["a"]);
        let query = QUERY.replace("isBlocked", "isBlocked advisoryPolicy");
        let result = engine
            .read_query(None, &query, Some("Tasks"), &variables())
            .await
            .unwrap();
        assert!(!matches!(result, ReadResult::Hit { .. }));
    });
}

#[path = "task_dependency_optimistic/settlement.rs"]
mod settlement;
