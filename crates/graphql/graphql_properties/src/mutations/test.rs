use std::sync::{Arc, Mutex};

use async_graphql::{EmptySubscription, Object, Schema};

use super::*;

#[derive(Default)]
struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn health(&self) -> bool {
        true
    }
}

type CapturedWrite = (
    entity_kind::EntityType,
    String,
    Uuid,
    Option<SetPropertyValue>,
);

type CapturedOptionsWrite = (
    entity_kind::EntityType,
    String,
    Vec<(Uuid, Vec<Uuid>, Vec<Uuid>)>,
);

#[derive(Clone)]
struct CapturingWriter {
    write: Arc<Mutex<Option<CapturedWrite>>>,
    options_write: Arc<Mutex<Option<CapturedOptionsWrite>>>,
    dependency_delta: Arc<Mutex<Option<properties_core::model::TaskDependencyDelta>>>,
    property: EntityPropertyWithDefinition,
    affected_task_ids: Vec<Uuid>,
}

impl crate::PropertyCatalogWriter for CapturingWriter {}
impl EntityPropertyWriter for CapturingWriter {
    async fn apply_entity_property_options(
        &self,
        entity: entity_kind::Entity<'static>,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), rootcause::Report> {
        self.update_entity_property_options(
            entity.entity_type,
            entity.entity_id.into_owned(),
            updates,
        )
        .await?;
        Ok(())
    }
    async fn delete_entity_property(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _entity_property_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        Ok(())
    }

    async fn set_entity_property(
        &self,
        entity_type: entity_kind::EntityType,
        entity_id: String,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
        *self.write.lock().expect("capture mutex poisoned") =
            Some((entity_type, entity_id, property_definition_id, value));
        Ok(self.property.clone())
    }

    async fn set_task_property(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        let property = self
            .set_entity_property(
                entity_kind::EntityType::Document,
                task_id.to_string(),
                property_definition_id,
                value,
            )
            .await?;
        Ok(properties_core::model::EntityPropertyMutation {
            property,
            affected_task_ids: self.affected_task_ids.clone(),
        })
    }

    async fn apply_task_dependency_delta(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        delta: properties_core::model::TaskDependencyDelta,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        *self
            .dependency_delta
            .lock()
            .expect("capture mutex poisoned") = Some(delta);
        Ok(properties_core::model::EntityPropertyMutation {
            property: self.property.clone(),
            affected_task_ids: self.affected_task_ids.clone(),
        })
    }

    async fn update_entity_property_options(
        &self,
        entity_type: entity_kind::EntityType,
        entity_id: String,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
        *self.options_write.lock().expect("capture mutex poisoned") = Some((
            entity_type,
            entity_id,
            updates
                .into_iter()
                .map(|update| {
                    (
                        update.property_definition_id,
                        update.add_option_ids,
                        update.remove_option_ids,
                    )
                })
                .collect(),
        ));
        Ok(vec![self.property.clone()])
    }
}

#[tokio::test]
async fn set_entity_property_forwards_to_writer() {
    let property_assignment_id = Uuid::from_u128(3);
    let property_definition_id = Uuid::from_u128(1);
    let option_id = Uuid::from_u128(2);
    let now = chrono::Utc::now();
    let writer = CapturingWriter {
        write: Arc::default(),
        options_write: Arc::default(),
        dependency_delta: Arc::default(),
        affected_task_ids: Vec::new(),
        property: EntityPropertyWithDefinition {
            property: properties_types::service::entity_property::EntityProperty {
                id: property_assignment_id,
                entity_id: "task-1".to_owned(),
                entity_type: properties_types::EntityType::Task,
                property_definition_id,
                created_at: now,
                updated_at: now,
            },
            definition: properties_types::service::property_definition::PropertyDefinition {
                id: property_definition_id,
                owner: properties_types::PropertyOwner::System,
                display_name: "Status".to_owned(),
                data_type: properties_types::DataType::SelectString,
                is_multi_select: false,
                specific_entity_type: Some(properties_types::EntityType::Task),
                created_at: now,
                updated_at: now,
                is_system: true,
                is_metadata: false,
            },
            value: Some(
                properties_types::service::property_value::PropertyValue::SelectOption(vec![
                    option_id,
                ]),
            ),
            options: None,
        },
    };
    let writer_data = writer.clone();
    let schema = Schema::build(
        QueryRoot,
        PropertiesMutationRoot::<CapturingWriter>::new(),
        EmptySubscription,
    )
    .data(writer_data)
    .finish();
    let response = schema
        .execute(format!(
            r#"
            mutation {{
                setEntityProperty(input: {{
                    entityType: DOCUMENT,
                    entityId: "task-1",
                    propertyDefinitionId: "{property_definition_id}",
                    value: {{ selectOption: "{option_id}" }}
                }}) {{
                    id
                    propertyDefinitionId
                    displayName
                    dataType
                    isMultiSelect
                    specificEntityType
                    isSystem
                    isMetadata
                    value {{
                        __typename
                        ... on GraphqlSelectOptionPropertyValue {{
                            optionIds
                        }}
                    }}
                }}
            }}
            "#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({
            "setEntityProperty": {
                "id": property_assignment_id.to_string(),
                "propertyDefinitionId": property_definition_id.to_string(),
                "displayName": "Status",
                "dataType": "SELECT_STRING",
                "isMultiSelect": false,
                "specificEntityType": "TASK",
                "isSystem": true,
                "isMetadata": false,
                "value": {
                    "__typename": "GraphqlSelectOptionPropertyValue",
                    "optionIds": [option_id.to_string()],
                },
            }
        })
    );
    assert_eq!(
        writer.write.lock().expect("capture mutex poisoned").clone(),
        Some((
            entity_kind::EntityType::Document,
            "task-1".to_string(),
            property_definition_id,
            Some(SetPropertyValue::SelectOption { option_id }),
        ))
    );
}

/// A user-owned multi-select tag property carrying `option_ids`.
fn tag_property(
    property_assignment_id: Uuid,
    property_definition_id: Uuid,
    option_ids: Vec<Uuid>,
) -> EntityPropertyWithDefinition {
    let now = chrono::Utc::now();
    EntityPropertyWithDefinition {
        property: properties_types::service::entity_property::EntityProperty {
            id: property_assignment_id,
            entity_id: "doc-1".to_owned(),
            entity_type: properties_types::EntityType::Document,
            property_definition_id,
            created_at: now,
            updated_at: now,
        },
        definition: properties_types::service::property_definition::PropertyDefinition {
            id: property_definition_id,
            owner: properties_types::PropertyOwner::User {
                user_id: "macro|austin@macro.com".to_owned(),
            },
            display_name: "Tags".to_owned(),
            data_type: properties_types::DataType::Tag,
            is_multi_select: true,
            specific_entity_type: None,
            created_at: now,
            updated_at: now,
            is_system: false,
            is_metadata: false,
        },
        value: Some(
            properties_types::service::property_value::PropertyValue::SelectOption(option_ids),
        ),
        options: None,
    }
}

#[tokio::test]
async fn update_entity_property_options_forwards_deltas_and_returns_properties() {
    let property_assignment_id = Uuid::from_u128(7);
    let property_definition_id = Uuid::from_u128(4);
    let added_option_id = Uuid::from_u128(5);
    let removed_option_id = Uuid::from_u128(6);
    let writer = CapturingWriter {
        write: Arc::default(),
        options_write: Arc::default(),
        dependency_delta: Arc::default(),
        affected_task_ids: Vec::new(),
        property: tag_property(
            property_assignment_id,
            property_definition_id,
            vec![added_option_id],
        ),
    };
    let writer_data = writer.clone();
    let schema = Schema::build(
        QueryRoot,
        PropertiesMutationRoot::<CapturingWriter>::new(),
        EmptySubscription,
    )
    .data(writer_data)
    .finish();
    let response = schema
        .execute(format!(
            r#"
            mutation {{
                updateEntityPropertyOptions(input: {{
                    entityType: DOCUMENT,
                    entityId: "doc-1",
                    properties: [{{
                        propertyDefinitionId: "{property_definition_id}",
                        addOptionIds: ["{added_option_id}"],
                        removeOptionIds: ["{removed_option_id}"]
                    }}]
                }}) {{
                    id
                    propertyDefinitionId
                    dataType
                    isMultiSelect
                    value {{
                        __typename
                        ... on GraphqlSelectOptionPropertyValue {{
                            optionIds
                        }}
                    }}
                }}
            }}
            "#
        ))
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({
            "updateEntityPropertyOptions": [{
                "id": property_assignment_id.to_string(),
                "propertyDefinitionId": property_definition_id.to_string(),
                "dataType": "TAG",
                "isMultiSelect": true,
                "value": {
                    "__typename": "GraphqlSelectOptionPropertyValue",
                    "optionIds": [added_option_id.to_string()],
                },
            }]
        })
    );
    assert_eq!(
        writer
            .options_write
            .lock()
            .expect("capture mutex poisoned")
            .clone(),
        Some((
            entity_kind::EntityType::Document,
            "doc-1".to_string(),
            vec![(
                property_definition_id,
                vec![added_option_id],
                vec![removed_option_id],
            )],
        ))
    );
}

struct EffectReader;

impl crate::task_dependencies::TaskDependencyReader for EffectReader {
    fn load<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> futures::future::BoxFuture<
        'a,
        Result<
            std::collections::HashMap<Uuid, crate::task_dependencies::TaskDependencyData>,
            rootcause::Report,
        >,
    > {
        Box::pin(async move {
            Ok(ids
                .iter()
                .map(|id| {
                    (
                        *id,
                        crate::task_dependencies::TaskDependencyData {
                            facts: properties_core::task_dependency_state::TaskDependencyState {
                                task_id: *id,
                                ..Default::default()
                            },
                            blocker_receipts: vec![],
                        },
                    )
                })
                .collect())
        })
    }
}

#[tokio::test]
async fn task_effects_include_neighbors_removed_between_pre_read_and_write() {
    let task = Uuid::from_u128(1);
    let removed = Uuid::from_u128(2);
    let definition = system_properties_core::model::SystemPropertyKey::DEPENDS_ON_UUID;
    let now = chrono::Utc::now();
    let writer = CapturingWriter {
        write: Arc::default(),
        options_write: Arc::default(),
        dependency_delta: Arc::default(),
        affected_task_ids: vec![task, removed],
        property: EntityPropertyWithDefinition {
            property: properties_types::service::entity_property::EntityProperty {
                id: Uuid::from_u128(3),
                entity_id: task.to_string(),
                entity_type: properties_types::EntityType::Task,
                property_definition_id: definition,
                created_at: now,
                updated_at: now,
            },
            definition: properties_types::service::property_definition::PropertyDefinition {
                id: definition,
                owner: properties_types::PropertyOwner::System,
                display_name: "Depends On".to_string(),
                data_type: properties_types::DataType::Entity,
                is_multi_select: true,
                specific_entity_type: Some(properties_types::EntityType::Task),
                created_at: now,
                updated_at: now,
                is_system: true,
                is_metadata: false,
            },
            value: None,
            options: None,
        },
    };
    let added = Uuid::from_u128(4);
    // Neither read exposes the removed neighbor; only the committed receipt does.
    let loader = crate::task_dependencies::task_dependency_loader(
        MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap(),
        EffectReader,
    );
    let properties = crate::entity_properties_loader(
        MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap(),
        crate::NoOpEntityPropertyReader,
    );
    let schema = Schema::build(
        QueryRoot,
        PropertiesMutationRoot::<CapturingWriter>::new(),
        EmptySubscription,
    )
    .data(writer.clone())
    .data(loader)
    .data(crate::task_state_property_loader(&properties))
    .data(properties)
    .finish();
    let response = schema
        .execute(format!(
            r#"mutation {{ setTaskProperty(input: {{
            entityType: DOCUMENT, entityId: "{task}",
            propertyDefinitionId: "{definition}", addIds: ["{added}"], removeIds: ["{removed}"]
        }}) {{ effectsComplete tasks {{ id }} }} }}"#
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["setTaskProperty"]["effectsComplete"], true);
    let ids = data["setTaskProperty"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|state| state["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(ids.contains(&removed.to_string().as_str()));
    assert!(ids.contains(&task.to_string().as_str()));
    let delta = writer.dependency_delta.lock().unwrap();
    let delta = delta
        .as_ref()
        .expect("GraphQL forwards the dependency delta");
    assert_eq!(delta.add_ids, [added]);
    assert_eq!(delta.remove_ids, [removed]);
}

struct RejectingPropertyWriter {
    blocked: bool,
}

impl crate::PropertyCatalogWriter for RejectingPropertyWriter {}
impl EntityPropertyWriter for RejectingPropertyWriter {
    async fn apply_entity_property_options(
        &self,
        _entity: entity_kind::Entity<'static>,
        _updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!(properties_core::error::PropertiesErr::TaskCompletionBlocked).into())
    }
    async fn delete_entity_property(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _entity_property_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!("unexpected deletion"))
    }

    async fn set_entity_property(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
        Err(
            rootcause::report!(properties_core::error::PropertiesErr::TaskCompletionBlocked)
                .context("property write failed")
                .into(),
        )
    }

    async fn set_task_property(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        use properties_core::error::PropertiesErr;
        let error = if self.blocked {
            PropertiesErr::TaskCompletionBlocked
        } else {
            PropertiesErr::Validation("Task is blocked".into())
        };
        Err(rootcause::report!(error)
            .context("task property write failed")
            .into())
    }

    async fn apply_task_dependency_delta(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _delta: properties_core::model::TaskDependencyDelta,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        Err(rootcause::report!("unexpected dependency delta"))
    }

    async fn update_entity_property_options(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
        use properties_core::error::PropertiesErr;
        use system_properties_core::model::SystemPropertyKey;
        let error = if updates.iter().any(|update| {
            matches!(
                update.property_definition_id,
                SystemPropertyKey::DEPENDS_ON_UUID | SystemPropertyKey::BLOCKING_UUID
            )
        }) {
            PropertiesErr::DependencyOptionDeltaUnsupported
        } else {
            PropertiesErr::TaskCompletionBlocked
        };
        Err(rootcause::report!(error)
            .context("option write failed")
            .into())
    }
}

#[tokio::test]
async fn task_completion_rejection_preserves_typed_code_through_wrapped_writer_report() {
    let task = Uuid::from_u128(1);
    let definition = system_properties_core::model::SystemPropertyKey::STATUS_UUID;
    let completed = system_properties_core::model::StatusOption::Completed.uuid();
    for blocked in [true, false] {
        let loader = crate::task_dependencies::task_dependency_loader(
            MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap(),
            EffectReader,
        );
        let properties = crate::entity_properties_loader(
            MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap(),
            crate::NoOpEntityPropertyReader,
        );
        let schema = Schema::build(
            QueryRoot,
            PropertiesMutationRoot::<RejectingPropertyWriter>::new(),
            EmptySubscription,
        )
        .data(RejectingPropertyWriter { blocked })
        .data(loader)
        .data(crate::task_state_property_loader(&properties))
        .data(properties)
        .finish();
        let response = schema
            .execute(format!(
                r#"mutation {{ setTaskProperty(input: {{
                    entityType: DOCUMENT, entityId: "{task}",
                    propertyDefinitionId: "{definition}",
                    value: {{ selectOption: "{completed}" }}
                }}) {{ effectsComplete }} }}"#
            ))
            .await;
        assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
        let extensions = response.errors[0].extensions.as_ref();
        if blocked {
            let extensions = extensions.expect("blocked completion recovery extensions");
            assert_eq!(
                extensions.get("code"),
                Some(&async_graphql::value!("TASK_BLOCKED"))
            );
            assert_eq!(
                extensions.get("taskId"),
                Some(&async_graphql::value!(task.to_string()))
            );
        } else {
            assert!(extensions.is_none());
        }
    }
}

#[tokio::test]
async fn generic_property_writers_preserve_typed_completion_error_extensions() {
    let schema = Schema::build(
        QueryRoot,
        PropertiesMutationRoot::<RejectingPropertyWriter>::new(),
        EmptySubscription,
    )
    .data(RejectingPropertyWriter { blocked: true })
    .finish();
    let definition = system_properties_core::model::SystemPropertyKey::STATUS_UUID;
    let completed = system_properties_core::model::StatusOption::Completed.uuid();
    for operation in [
        format!(
            r#"setEntityProperty(input: {{
            entityType: DOCUMENT, entityId: "task",
            propertyDefinitionId: "{definition}",
            value: {{ selectOption: "{completed}" }}
        }}) {{ id }}"#
        ),
        format!(
            r#"updateEntityPropertyOptions(input: {{
            entityType: DOCUMENT, entityId: "task",
            properties: [{{ propertyDefinitionId: "{definition}",
                addOptionIds: ["{completed}"], removeOptionIds: [] }}]
        }}) {{ id }}"#
        ),
    ] {
        let response = schema.execute(format!("mutation {{ {operation} }}")).await;
        assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
        assert_eq!(
            response.errors[0]
                .extensions
                .as_ref()
                .and_then(|extensions| extensions.get("code")),
            Some(&async_graphql::value!("TASK_BLOCKED")),
        );
    }
}

#[tokio::test]
async fn bulk_dependency_option_refusals_preserve_the_typed_code() {
    let schema = Schema::build(
        QueryRoot,
        PropertiesMutationRoot::<RejectingPropertyWriter>::new(),
        EmptySubscription,
    )
    .data(RejectingPropertyWriter { blocked: true })
    .finish();
    for definition in [
        system_properties_core::model::SystemPropertyKey::DEPENDS_ON_UUID,
        system_properties_core::model::SystemPropertyKey::BLOCKING_UUID,
    ] {
        let added = Uuid::from_u128(3);
        let removed = Uuid::from_u128(4);
        let response = schema
            .execute(format!(
                r#"mutation {{ updateEntityPropertyOptions(input: {{
                entityType: DOCUMENT, entityId: "task",
                properties: [{{ propertyDefinitionId: "{definition}",
                    addOptionIds: ["{added}"], removeOptionIds: ["{removed}"] }}]
            }}) {{ id }} }}"#
            ))
            .await;
        assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
        assert_eq!(
            response.errors[0]
                .extensions
                .as_ref()
                .and_then(|extensions| extensions.get("code")),
            Some(&async_graphql::value!(
                "DEPENDENCY_OPTION_DELTA_UNSUPPORTED"
            )),
        );
    }
}
