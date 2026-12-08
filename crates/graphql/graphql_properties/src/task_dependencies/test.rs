use super::*;
use crate::{NoOpEntityPropertyReader, entity_properties_loader};
use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema};
use std::sync::Mutex;

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap()
}

/// A schema whose dependency states read properties through the request's
/// property loader, as the document storage service wires it.
fn schema_with<R: EntityPropertyReader>(
    reader: impl TaskDependencyReader,
    properties: R,
) -> Schema<Query, EmptyMutation, EmptySubscription> {
    let properties = entity_properties_loader(viewer(), properties);
    Schema::build(Query, EmptyMutation, EmptySubscription)
        .data(task_dependency_loader(viewer(), reader))
        .data(task_state_property_loader(&properties))
        .data(properties)
        .finish()
}

fn schema(reader: impl TaskDependencyReader) -> Schema<Query, EmptyMutation, EmptySubscription> {
    schema_with(reader, NoOpEntityPropertyReader)
}

struct Reader {
    visible: Vec<Uuid>,
    calls: Arc<Mutex<Vec<Vec<Uuid>>>>,
    dependent: Option<Uuid>,
}

impl TaskDependencyReader for Reader {
    fn load<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, TaskDependencyData>, rootcause::Report>> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(ids.to_vec());
            Ok(ids
                .iter()
                .filter(|id| self.visible.contains(id))
                .map(|id| {
                    (
                        *id,
                        TaskDependencyData {
                            facts: TaskDependencyState {
                                task_id: *id,
                                dependent_ids: if *id == self.visible[0] {
                                    self.dependent.into_iter().collect()
                                } else {
                                    vec![]
                                },
                                ..TaskDependencyState::default()
                            },
                            blocker_receipts: vec![],
                        },
                    )
                })
                .collect())
        })
    }
}

struct Query;
#[Object]
impl Query {
    async fn dependents(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
        load_dependent_tasks(ctx, Uuid::parse_str(id.as_str())?).await
    }

    async fn states(
        &self,
        ctx: &Context<'_>,
        ids: Vec<ID>,
    ) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
        load_task_dependency_batch(ctx, ids).await
    }

    async fn blockers(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
        load_blocker_tasks(ctx, Uuid::parse_str(id.as_str())?).await
    }

    async fn effects(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
        let id = Uuid::parse_str(id.as_str())?;
        load_task_property_effects(ctx, id, vec![id]).await
    }

    /// The shape of the task view's EntityProperties read: the entity's own
    /// property edge beside its dependency state.
    async fn task(&self, ctx: &Context<'_>, id: ID) -> async_graphql::Result<TaskEntity> {
        let _ = ctx;
        Ok(TaskEntity(Uuid::parse_str(id.as_str())?))
    }

    async fn page(
        &self,
        ctx: &Context<'_>,
        ids: Vec<ID>,
    ) -> async_graphql::Result<Vec<TaskEntity>> {
        let ids = ids
            .iter()
            .map(|id| Uuid::parse_str(id.as_str()))
            .collect::<Result<Vec<_>, _>>()?;
        prefetch_task_dependencies(ctx, ids.clone()).await;
        Ok(ids.into_iter().map(TaskEntity).collect())
    }
}

struct TaskEntity(Uuid);

#[Object]
impl TaskEntity {
    async fn properties(&self, ctx: &Context<'_>) -> async_graphql::Result<Vec<GraphqlProperty>> {
        crate::load_entity_properties::<CountingProperties>(
            ctx,
            entity_kind::EntityType::Document.with_entity_string(self.0.to_string()),
        )
        .await
    }

    async fn task_dependencies(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlTaskDependencyState>> {
        load_task_dependencies(ctx, self.0).await
    }
}

/// Records every property read; tasks have no assignments.
#[derive(Clone, Default)]
struct CountingProperties {
    calls: Arc<Mutex<Vec<Vec<String>>>>,
}

impl EntityPropertyReader for CountingProperties {
    async fn get_definitions(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _scope: crate::definitions::GraphqlPropertyDefinitionScope,
        _for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<
        Vec<properties_types::service::property_definition::PropertyDefinition>,
        rootcause::Report,
    > {
        Ok(vec![])
    }

    async fn get_definitions_with_options(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _scope: crate::definitions::GraphqlPropertyDefinitionScope,
        _for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<
        Vec<properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions>,
        rootcause::Report,
    >{
        Ok(vec![])
    }

    async fn get_options(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _property_definition_ids: &[Uuid],
    ) -> Result<
        HashMap<Uuid, Vec<properties_types::service::property_option::PropertyOption>>,
        rootcause::Report,
    > {
        Ok(HashMap::new())
    }

    async fn get_tag_sets(
        &self,
        _user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<properties_core::model::TagSet>, rootcause::Report> {
        Ok(vec![])
    }

    async fn get_properties(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> Result<
        HashMap<entity_kind::Entity<'static>, Vec<EntityPropertyWithDefinition>>,
        rootcause::Report,
    > {
        let mut ids = keys
            .iter()
            .map(|key| key.entity_id.to_string())
            .collect::<Vec<_>>();
        ids.sort();
        self.calls.lock().unwrap().push(ids);
        Ok(keys.iter().cloned().map(|key| (key, vec![])).collect())
    }
}

#[test]
fn wrapped_dependency_refusals_have_stable_codes() {
    use properties_core::error::PropertiesErr;
    for (reason, code) in [
        (PropertiesErr::DependencyCycle, "DEPENDENCY_CYCLE"),
        (
            PropertiesErr::DependencySelfReference,
            "DEPENDENCY_SELF_REFERENCE",
        ),
        (
            PropertiesErr::DependencyAccessDenied,
            "DEPENDENCY_FORBIDDEN",
        ),
        (
            PropertiesErr::DependencyOptionDeltaUnsupported,
            "DEPENDENCY_OPTION_DELTA_UNSUPPORTED",
        ),
    ] {
        let report = rootcause::report!(reason).context("task property write failed");
        let error = task_property_error(report.into(), None);
        assert_eq!(
            error.extensions.unwrap().get("code"),
            Some(&async_graphql::Value::from(code))
        );
    }
}

#[tokio::test]
async fn batch_omits_unavailable_tasks_and_rejects_oversized_input_before_loading() {
    let visible = Uuid::from_u128(1);
    let hidden = Uuid::from_u128(2);
    let calls = Arc::new(Mutex::new(vec![]));
    let schema = schema(Reader {
        visible: vec![visible],
        calls: calls.clone(),
        dependent: None,
    });
    let response = schema
        .execute(format!(
            r#"{{ states(ids:["{visible}","{hidden}"]) {{ id isBlocked }} }}"#
        ))
        .await;
    assert!(response.errors.is_empty());
    let data = response.data.into_json().unwrap();
    assert_eq!(data["states"].as_array().unwrap().len(), 1);
    assert_eq!(data["states"][0]["id"], visible.to_string());
    assert_eq!(calls.lock().unwrap().len(), 1);

    let before = calls.lock().unwrap().len();
    let ids = vec![format!("\"{visible}\""); 501].join(",");
    let oversized = schema
        .execute(format!("{{ states(ids:[{ids}]) {{ id }} }}"))
        .await;
    assert!(!oversized.errors.is_empty());
    assert_eq!(calls.lock().unwrap().len(), before);
}

#[tokio::test]
async fn post_write_effects_include_dependents_absent_from_the_old_snapshot() {
    let task = Uuid::from_u128(1);
    let dependent = Uuid::from_u128(2);
    let schema = schema(Reader {
        visible: vec![task, dependent],
        calls: Arc::new(Mutex::new(vec![])),
        dependent: Some(dependent),
    });
    let response = schema
        .execute(format!(r#"{{ effects(id:"{task}") {{ id }} }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let ids = data["effects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|state| state["id"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec![task.to_string(), dependent.to_string()]);
}

struct PrivacyReader(TaskDependencyData);

impl TaskDependencyReader for PrivacyReader {
    fn load<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, TaskDependencyData>, rootcause::Report>> {
        Box::pin(async move {
            Ok(ids
                .iter()
                .filter(|id| **id == self.0.facts.task_id)
                .map(|id| (*id, self.0.clone()))
                .collect())
        })
    }
}

#[tokio::test]
async fn readable_task_exposes_only_authorized_open_ids_without_narrowing_aggregate() {
    let task = Uuid::from_u128(1);
    let public = Uuid::from_u128(2);
    let private = Uuid::from_u128(3);
    // Private status changes and deletion change only the full aggregate, not
    // visibility evidence. Opaque graph membership remains canonical.
    for (visible, open) in [
        (vec![], vec![private]),
        (vec![public], vec![public, private]),
        (vec![public], vec![private]),
        (vec![public], vec![public]),
        (vec![public], vec![]),
    ] {
        let reader = PrivacyReader(TaskDependencyData {
            facts: TaskDependencyState {
                task_id: task,
                blocker_ids: vec![public, private],
                open_blocker_ids: open.clone(),
                completion_policy_enabled: true,
                ..Default::default()
            },
            blocker_receipts: visible
                .iter()
                .map(|id| {
                    ViewReceipt::dangerously_assert_authenticated_user(
                        MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap(),
                        &id.to_string(),
                        entity_kind::EntityType::Document,
                    )
                })
                .collect(),
        });
        let schema = schema(reader);
        let response = schema.execute(format!(r#"{{ states(ids:["{task}","{private}"]) {{ id isBlocked completionPolicyEnabled openBlockerIds visibleBlockerIds }} }}"#)).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let states = data["states"].as_array().unwrap();
        assert_eq!(states.len(), 1);
        assert_eq!(states[0]["isBlocked"], !open.is_empty());
        assert_eq!(states[0]["completionPolicyEnabled"], true);
        assert_eq!(
            states[0]["visibleBlockerIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect::<Vec<_>>(),
            visible.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
        let expected = open
            .into_iter()
            .filter(|id| visible.contains(id))
            .collect::<Vec<_>>();
        assert_eq!(
            states[0]["openBlockerIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect::<Vec<_>>(),
            expected.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn dependent_states_authorize_both_hops_and_reject_recursive_selection() {
    let root = Uuid::from_u128(1);
    let dependent = Uuid::from_u128(2);
    for visible in [vec![root, dependent], vec![root], vec![dependent]] {
        let calls = Arc::new(Mutex::new(vec![]));
        let schema = schema(Reader {
            visible: visible.clone(),
            calls: calls.clone(),
            dependent: Some(dependent),
        });
        let response = schema
            .execute(format!(
                r#"{{ dependents(id:"{root}") {{ __typename id isBlocked }} }}"#
            ))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let states = data["dependents"].as_array().unwrap();
        if visible.contains(&root) && visible.contains(&dependent) {
            assert_eq!(states.len(), 1);
            assert_eq!(states[0]["id"], dependent.to_string());
            assert_eq!(states[0]["__typename"], "GraphqlTaskDependencyState");
        } else {
            assert!(states.is_empty());
        }
        let before = calls.lock().unwrap().len();
        let invalid = schema
            .execute(format!(
                r#"{{ states(ids:["{root}"]) {{ dependentTasks {{ id }} }} }}"#
            ))
            .await;
        assert!(!invalid.errors.is_empty());
        assert_eq!(calls.lock().unwrap().len(), before);
    }
}

/// Answers states for the readable tasks; the root lists every task as a
/// prerequisite and holds view receipts for `receipted`.
struct BlockerReader {
    root: Uuid,
    readable: Vec<Uuid>,
    receipted: Vec<Uuid>,
    prerequisites: Vec<Uuid>,
}

impl TaskDependencyReader for BlockerReader {
    fn load<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, TaskDependencyData>, rootcause::Report>> {
        Box::pin(async move {
            Ok(ids
                .iter()
                .filter(|id| self.readable.contains(id))
                .map(|id| {
                    let root = *id == self.root;
                    let facts = TaskDependencyState {
                        task_id: *id,
                        blocker_ids: if root {
                            self.prerequisites.clone()
                        } else {
                            vec![]
                        },
                        ..TaskDependencyState::default()
                    };
                    let blocker_receipts = if root {
                        self.receipted
                            .iter()
                            .map(|id| {
                                ViewReceipt::dangerously_assert_authenticated_user(
                                    viewer(),
                                    &id.to_string(),
                                    entity_kind::EntityType::Document,
                                )
                            })
                            .collect()
                    } else {
                        vec![]
                    };
                    (
                        *id,
                        TaskDependencyData {
                            facts,
                            blocker_receipts,
                        },
                    )
                })
                .collect())
        })
    }
}

#[tokio::test]
async fn blocker_states_cover_only_visible_prerequisites_the_viewer_can_read() {
    let root = Uuid::from_u128(1);
    let public = Uuid::from_u128(2);
    let unreceipted = Uuid::from_u128(3);
    let unreadable = Uuid::from_u128(4);
    // The root's receipts decide which prerequisites are visible; each visible
    // one must also load as its own state, as `taskDependencyStates` requires.
    let schema = schema(BlockerReader {
        root,
        readable: vec![root, public, unreceipted],
        receipted: vec![public, unreadable],
        prerequisites: vec![public, unreceipted, unreadable],
    });
    let response = schema
        .execute(format!(r#"{{ blockers(id:"{root}") {{ id }} }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["blockers"],
        serde_json::json!([{ "id": public.to_string() }])
    );

    let hidden_root = schema_with(
        BlockerReader {
            root,
            readable: vec![public],
            receipted: vec![public],
            prerequisites: vec![public],
        },
        NoOpEntityPropertyReader,
    );
    let response = hidden_root
        .execute(format!(r#"{{ blockers(id:"{root}") {{ id }} }}"#))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["blockers"],
        serde_json::json!([])
    );
}

#[tokio::test]
async fn a_task_and_its_dependency_state_share_one_property_read() {
    let task = Uuid::from_u128(1);
    let properties = CountingProperties::default();
    let schema = schema_with(
        Reader {
            visible: vec![task],
            calls: Arc::new(Mutex::new(vec![])),
            dependent: None,
        },
        properties.clone(),
    );
    let response = schema
        .execute(format!(
            r#"{{ task(id:"{task}") {{ properties {{ id }} taskDependencies {{ id properties {{ id }} }} }} }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        *properties.calls.lock().unwrap(),
        vec![vec![task.to_string()]]
    );
}

#[tokio::test]
async fn a_cached_page_loads_its_task_states_in_one_batch() {
    let tasks = (1..=20).map(Uuid::from_u128).collect::<Vec<_>>();
    let calls = Arc::new(Mutex::new(vec![]));
    let properties = entity_properties_loader(viewer(), NoOpEntityPropertyReader);
    let dependencies = task_dependency_loader(
        viewer(),
        Reader {
            visible: tasks.clone(),
            calls: calls.clone(),
            dependent: None,
        },
    );
    // A stream page turns both caches on; its items then read the prefetch.
    properties.enable_all_cache(true);
    dependencies.enable_all_cache(true);
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription)
        .data(task_state_property_loader(&properties))
        .data(properties)
        .data(dependencies)
        .finish();
    let ids = tasks
        .iter()
        .map(|id| format!("\"{id}\""))
        .collect::<Vec<_>>()
        .join(",");
    let response = schema
        .execute(format!(
            r#"{{ page(ids:[{ids}]) {{ taskDependencies {{ id }} }} }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let mut sorted = tasks.clone();
    sorted.sort();
    let mut loaded = calls.lock().unwrap().clone();
    for batch in &mut loaded {
        batch.sort();
    }
    assert_eq!(loaded, vec![sorted]);
}
