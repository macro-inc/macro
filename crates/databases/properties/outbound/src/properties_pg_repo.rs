//! PostgreSQL implementation for properties repository.

use document_sub_type::DocumentSubType;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_value::PropertyValue;
use properties_types::{EntityReference, EntityType};
use sqlx::{Pool, Postgres};
use std::collections::HashMap;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

use super::{
    entity_properties_get_query, entity_property_queries, metadata_queries,
    property_definition_queries, property_option_queries, tag_promotion_queries,
    task_dependency_queries, task_property_queries,
};
use properties_core::model::{
    CreatePropertyDefinitionOutcome, CreatePropertyOptionWithIdOutcome, EntityPropertiesKey,
    EntityPropertyInfo, EntityPropertyMutationSnapshot, GetOrCreatePropertyOptionResult,
    GetOrCreateTagDefinitionResult, PropertyDefinitionOwner, PropertyOptionReplaceOutcome,
    PropertyOptionReplacePlan, TagPromotionOutcome, TagRemapOutcome, UpdatePropertyOptionOutcome,
};
use properties_core::ports::{PropertiesRepo, TaskDependencyLinkOutcome};
use properties_types::DataType;
use properties_types::EntityPropertyReference;
use properties_types::service::document_metadata::DocumentMetadata;
use properties_types::service::project_metadata::ProjectMetadata;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::service::thread_metadata::ThreadMetadata;

/// PostgreSQL implementation of PropertiesRepo.
#[derive(Debug, Clone)]
pub struct PropertiesPgRepo {
    pool: Pool<Postgres>,
}

impl PropertiesPgRepo {
    /// Create a new PropertiesPgRepo.
    pub fn new(pool: Pool<Postgres>) -> Self {
        Self { pool }
    }
}

fn regroup_entity_properties(
    entity_refs: &[EntityReference],
    properties_by_entity_id: HashMap<String, Vec<EntityPropertyWithDefinition>>,
) -> HashMap<EntityPropertiesKey, Vec<EntityPropertyWithDefinition>> {
    let mut result = entity_refs
        .iter()
        .map(|entity_ref| (EntityPropertiesKey::from(entity_ref), Vec::new()))
        .collect::<HashMap<_, _>>();

    for property in properties_by_entity_id.into_values().flatten() {
        let key = EntityPropertiesKey {
            entity_id: property.property.entity_id.clone(),
            entity_type: property.property.entity_type,
        };
        result.entry(key).or_default().push(property);
    }

    result
}

impl PropertiesRepo for PropertiesPgRepo {
    type Err = anyhow::Error;

    #[tracing::instrument(skip(self))]
    async fn get_property_definition(
        &self,
        property_definition_id: Uuid,
    ) -> Result<Option<PropertyDefinition>, Self::Err> {
        property_definition_queries::get_property_definition(&self.pool, property_definition_id)
            .await
    }

    #[tracing::instrument(skip(self, user_id))]
    async fn get_property_definition_with_owner(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team_id: Option<Uuid>,
    ) -> Result<Option<PropertyDefinition>, Self::Err> {
        property_definition_queries::get_property_definition_with_owner(
            &self.pool,
            property_definition_id,
            user_id,
            team_id,
        )
        .await
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn list_property_definitions(
        &self,
        team_id: Option<Uuid>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
    ) -> Result<Vec<PropertyDefinition>, Self::Err> {
        property_definition_queries::list_property_definitions(
            &self.pool,
            team_id,
            user_id,
            include_system,
        )
        .await
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn list_property_definitions_with_options(
        &self,
        team_id: Option<Uuid>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, Self::Err> {
        property_definition_queries::list_property_definitions_with_options(
            &self.pool,
            team_id,
            user_id,
            include_system,
        )
        .await
    }

    #[tracing::instrument(skip(self, options, owner), err)]
    async fn create_property_definition(
        &self,
        owner: PropertyDefinitionOwner<'_>,
        display_name: &str,
        data_type: DataType,
        is_multi_select: bool,
        specific_entity_type: Option<EntityType>,
        options: Vec<PropertyOption>,
    ) -> Result<CreatePropertyDefinitionOutcome, Self::Err> {
        property_definition_queries::create_property_definition(
            &self.pool,
            owner,
            display_name,
            data_type,
            is_multi_select,
            specific_entity_type,
            options,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn create_database_property_definition(
        &self,
        database_id: Uuid,
        display_name: &str,
        data_type: DataType,
        is_multi_select: bool,
        specific_entity_type: Option<EntityType>,
    ) -> Result<PropertyDefinition, Self::Err> {
        Ok(
            property_definition_queries::create_database_property_definition(
                &self.pool,
                macro_uuid::generate_uuid_v7(),
                database_id,
                display_name,
                data_type,
                is_multi_select,
                specific_entity_type,
            )
            .await?,
        )
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_property_definition(
        &self,
        property_definition_id: Uuid,
    ) -> Result<(), Self::Err> {
        property_definition_queries::delete_property_definition(&self.pool, property_definition_id)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_property_option(
        &self,
        option_id: Uuid,
    ) -> Result<Option<PropertyOption>, Self::Err> {
        property_option_queries::get_property_option(&self.pool, option_id).await
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn get_bindable_property_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &str,
        database_id: Uuid,
    ) -> Result<Option<PropertyDefinition>, Self::Err> {
        property_definition_queries::get_bindable_property_definition(
            &self.pool,
            property_definition_id,
            user_id,
            database_id,
        )
        .await
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn get_editable_property_definition_ids(
        &self,
        property_definition_ids: &[Uuid],
        user_id: &str,
    ) -> Result<Vec<Uuid>, Self::Err> {
        property_definition_queries::get_editable_property_definition_ids(
            &self.pool,
            property_definition_ids,
            user_id,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_property_definitions(
        &self,
        property_definition_ids: &[Uuid],
    ) -> Result<Vec<PropertyDefinition>, Self::Err> {
        property_definition_queries::get_property_definitions(&self.pool, property_definition_ids)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_property_definitions_with_options(
        &self,
        property_definition_ids: &[Uuid],
    ) -> Result<Vec<PropertyDefinitionWithOptions>, Self::Err> {
        property_definition_queries::get_property_definitions_with_options(
            &self.pool,
            property_definition_ids,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_property_options(
        &self,
        property_definition_id: Uuid,
    ) -> Result<Vec<PropertyOption>, Self::Err> {
        Ok(
            property_option_queries::get_property_options(&self.pool, property_definition_id)
                .await?,
        )
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn get_visible_property_options_batch(
        &self,
        property_definition_ids: &[Uuid],
        user_id: &MacroUserIdStr<'_>,
        team_id: Option<Uuid>,
    ) -> Result<HashMap<Uuid, Vec<PropertyOption>>, Self::Err> {
        property_definition_queries::get_visible_property_options_batch(
            &self.pool,
            property_definition_ids,
            user_id,
            team_id,
        )
        .await
    }

    // The value is never recorded: an option value can be a tag name.
    #[tracing::instrument(skip(self, value), err)]
    async fn create_property_option(
        &self,
        property_definition_id: Uuid,
        display_order: i32,
        value: PropertyOptionValue,
        color: Option<String>,
    ) -> Result<PropertyOption, Self::Err> {
        property_option_queries::create_property_option(
            &self.pool,
            property_definition_id,
            display_order,
            value,
            color,
        )
        .await
    }

    #[tracing::instrument(skip(self, value, color), err)]
    async fn create_property_option_with_id(
        &self,
        option_id: Uuid,
        property_definition_id: Uuid,
        display_order: i32,
        value: PropertyOptionValue,
        color: Option<String>,
    ) -> Result<CreatePropertyOptionWithIdOutcome, Self::Err> {
        property_option_queries::insert_property_option_unless_id_taken(
            &self.pool,
            option_id,
            property_definition_id,
            display_order,
            value,
            color,
        )
        .await
        .map_err(anyhow::Error::from)
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_or_create_property_option(
        &self,
        property_definition_id: Uuid,
        display_order: i32,
        value: PropertyOptionValue,
        color: Option<String>,
    ) -> Result<GetOrCreatePropertyOptionResult, Self::Err> {
        property_option_queries::get_or_create_property_option(
            &self.pool,
            property_definition_id,
            display_order,
            value,
            color,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn update_property_option(
        &self,
        option_id: Uuid,
        value: PropertyOptionValue,
        color: Option<String>,
        display_order: i32,
    ) -> Result<UpdatePropertyOptionOutcome, Self::Err> {
        property_option_queries::update_property_option(
            &self.pool,
            option_id,
            value,
            color,
            display_order,
        )
        .await
    }

    #[tracing::instrument(skip(self, plan), err)]
    async fn replace_property_options(
        &self,
        property_definition_id: Uuid,
        plan: &PropertyOptionReplacePlan,
    ) -> Result<PropertyOptionReplaceOutcome, Self::Err> {
        property_option_queries::replace_property_options(&self.pool, property_definition_id, plan)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_property_option(
        &self,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<Option<Vec<EntityPropertyMutationSnapshot>>, Self::Err> {
        property_option_queries::delete_property_option(
            &self.pool,
            property_definition_id,
            option_id,
        )
        .await
    }

    #[tracing::instrument(skip(self, owner), err)]
    async fn get_tag_definition(
        &self,
        owner: PropertyDefinitionOwner<'_>,
    ) -> Result<Option<PropertyDefinition>, Self::Err> {
        property_definition_queries::get_tag_definition(&self.pool, owner).await
    }

    #[tracing::instrument(skip(self, owner), err)]
    async fn get_or_create_tag_definition(
        &self,
        owner: PropertyDefinitionOwner<'_>,
    ) -> Result<GetOrCreateTagDefinitionResult, Self::Err> {
        property_definition_queries::get_or_create_tag_definition(&self.pool, owner).await
    }

    #[tracing::instrument(skip(self))]
    async fn promote_tag_option(
        &self,
        option_id: Uuid,
        source_definition_id: Uuid,
        target_definition_id: Uuid,
    ) -> Result<TagPromotionOutcome, Self::Err> {
        tag_promotion_queries::promote_tag_option(
            &self.pool,
            option_id,
            source_definition_id,
            target_definition_id,
        )
        .await
    }

    #[tracing::instrument(skip(self))]
    async fn merge_tag_option(
        &self,
        source_option_id: Uuid,
        source_definition_id: Uuid,
        target_option_id: Uuid,
        target_definition_id: Uuid,
    ) -> Result<Option<TagRemapOutcome>, Self::Err> {
        tag_promotion_queries::merge_tag_option(
            &self.pool,
            source_option_id,
            source_definition_id,
            target_option_id,
            target_definition_id,
        )
        .await
    }

    #[tracing::instrument(skip(self))]
    async fn count_valid_property_options(
        &self,
        property_definition_id: Uuid,
        option_ids: &[Uuid],
    ) -> Result<i64, Self::Err> {
        entity_property_queries::count_valid_property_options(
            &self.pool,
            property_definition_id,
            option_ids,
        )
        .await
    }

    #[tracing::instrument(skip(self, value))]
    async fn upsert_entity_property(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
        value: Option<PropertyValue>,
    ) -> Result<EntityPropertyMutationSnapshot, Self::Err> {
        entity_property_queries::upsert_entity_property(
            &self.pool,
            entity_id,
            entity_type,
            property_definition_id,
            value,
        )
        .await
        .map_err(|error| super::query_error::task_write_error(anyhow::Error::from(error)))
    }

    #[tracing::instrument(skip(self), err)]
    async fn attach_entity_property_if_absent(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
    ) -> Result<bool, Self::Err> {
        Ok(entity_property_queries::attach_entity_property_if_absent(
            &self.pool,
            entity_id,
            entity_type,
            property_definition_id,
        )
        .await?)
    }

    #[tracing::instrument(skip(self, agent), err)]
    async fn add_agent_assignee_unless_assigned(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
        agent: EntityReference,
    ) -> Result<Option<EntityPropertyMutationSnapshot>, Self::Err> {
        entity_property_queries::add_agent_assignee_unless_assigned(
            &self.pool,
            entity_id,
            entity_type,
            property_definition_id,
            agent,
        )
        .await
        .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self))]
    async fn add_entity_property_option(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<EntityPropertyMutationSnapshot, Self::Err> {
        entity_property_queries::add_entity_property_option(
            &self.pool,
            entity_id,
            entity_type,
            property_definition_id,
            option_id,
        )
        .await
        .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self))]
    async fn remove_entity_property_option(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<Option<EntityPropertyMutationSnapshot>, Self::Err> {
        entity_property_queries::remove_entity_property_option(
            &self.pool,
            entity_id,
            entity_type,
            property_definition_id,
            option_id,
        )
        .await
        .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self, updates), err)]
    async fn bulk_update_entity_property_options(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        updates: &[properties_core::model::EntityPropertyOptionUpdate],
    ) -> Result<Vec<properties_core::model::EntityPropertyOptionSelection>, Self::Err> {
        entity_property_queries::bulk_update_entity_property_options(
            &self.pool,
            entity_id,
            entity_type,
            updates,
        )
        .await
        .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self))]
    async fn link_parent_task(
        &self,
        task_id: Uuid,
        parent_task_id: Option<Uuid>,
    ) -> Result<Option<properties_types::service::entity_property::EntityProperty>, Self::Err> {
        task_property_queries::link_parent_task(&self.pool, task_id, parent_task_id).await
    }

    #[tracing::instrument(skip(self))]
    async fn link_subtasks(
        &self,
        task_id: Uuid,
        subtask_ids: Vec<Uuid>,
    ) -> Result<Option<properties_types::service::entity_property::EntityProperty>, Self::Err> {
        task_property_queries::link_subtasks(&self.pool, task_id, subtask_ids).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn existing_task_dependency_targets(
        &self,
        task_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, Self::Err> {
        let mut connection = self.pool.acquire().await?;
        task_dependency_queries::existing_targets(&mut connection, task_ids).await
    }

    async fn task_dependency_targets(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
    ) -> Result<Vec<Uuid>, Self::Err> {
        let mut connection = self.pool.acquire().await?;
        task_dependency_queries::targets(&mut connection, task_id, property_definition_id).await
    }

    async fn link_task_dependencies(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        expected: Vec<Uuid>,
        desired: Vec<Uuid>,
    ) -> Result<TaskDependencyLinkOutcome, Self::Err> {
        task_dependency_queries::link(
            &self.pool,
            task_id,
            property_definition_id,
            expected,
            desired,
        )
        .await
        .map_err(super::query_error::task_write_error)
    }

    async fn apply_task_dependency_delta(
        &self,
        task_id: Uuid,
        property_definition_id: Uuid,
        delta: properties_core::model::TaskDependencyDelta,
    ) -> Result<TaskDependencyLinkOutcome, Self::Err> {
        task_dependency_queries::apply_delta(&self.pool, task_id, property_definition_id, delta)
            .await
    }

    async fn get_entity_properties(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        tag_viewer_user_id: &str,
    ) -> Result<Vec<EntityPropertyInfo>, Self::Err> {
        entity_properties_get_query::get_entity_properties(
            &self.pool,
            entity_id,
            entity_type,
            tag_viewer_user_id,
        )
        .await
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn get_caller_tag_definitions(
        &self,
        user_id: &str,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, Self::Err> {
        property_definition_queries::get_caller_tag_definitions_with_options(&self.pool, user_id)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_entity_properties_batch(
        &self,
        entity_refs: Vec<EntityReference>,
    ) -> Result<HashMap<EntityPropertiesKey, Vec<EntityPropertyWithDefinition>>, Self::Err> {
        let properties_by_entity_id =
            entity_properties_get_query::get_bulk_entity_properties_values(
                &self.pool,
                &entity_refs,
            )
            .await?;

        Ok(regroup_entity_properties(
            &entity_refs,
            properties_by_entity_id,
        ))
    }

    #[tracing::instrument(skip(self, entity_refs, property_ids), err)]
    async fn get_entity_properties_batch_filtered(
        &self,
        entity_refs: Vec<EntityReference>,
        property_ids: Vec<Uuid>,
        tag_viewer_user_id: Option<&MacroUserIdStr<'_>>,
    ) -> Result<HashMap<EntityPropertiesKey, Vec<EntityPropertyWithDefinition>>, Self::Err> {
        let properties_by_entity_id =
            entity_properties_get_query::get_bulk_entity_properties_values_filtered(
                &self.pool,
                &entity_refs,
                &property_ids,
                tag_viewer_user_id,
            )
            .await?;

        Ok(regroup_entity_properties(
            &entity_refs,
            properties_by_entity_id,
        ))
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_entity_properties_with_definitions(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Vec<EntityPropertyWithDefinition>, Self::Err> {
        entity_properties_get_query::get_entity_properties_values(
            &self.pool,
            entity_id,
            entity_type,
        )
        .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn lookup_entity_property(
        &self,
        entity_property_id: Uuid,
    ) -> Result<Option<EntityPropertyReference>, Self::Err> {
        entity_properties_get_query::lookup_entity_property(&self.pool, entity_property_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_entity_property(&self, entity_property_id: Uuid) -> Result<(), Self::Err> {
        entity_property_queries::delete_entity_property(&self.pool, entity_property_id)
            .await
            .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_entity_properties(
        &self,
        entity_reference: &EntityReference,
    ) -> Result<Vec<properties_core::model::EntityPropertyMutationSnapshot>, Self::Err> {
        entity_property_queries::delete_entity_properties(&self.pool, entity_reference)
            .await
            .map_err(super::query_error::task_write_error)
    }

    #[tracing::instrument(skip(self, document_ids), fields(document_count = document_ids.len()), err)]
    async fn get_document_sub_types(
        &self,
        document_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, DocumentSubType>, Self::Err> {
        metadata_queries::get_document_sub_types(&self.pool, document_ids).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_document_metadata(
        &self,
        document_id: &str,
    ) -> Result<Option<DocumentMetadata>, Self::Err> {
        metadata_queries::get_document_metadata(&self.pool, document_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_thread_metadata(
        &self,
        thread_id: Uuid,
    ) -> Result<Option<ThreadMetadata>, Self::Err> {
        metadata_queries::get_thread_metadata(&self.pool, thread_id).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn get_project_metadata(
        &self,
        project_id: &str,
    ) -> Result<Option<ProjectMetadata>, Self::Err> {
        metadata_queries::get_project_metadata(&self.pool, project_id).await
    }

    #[tracing::instrument(skip(self, property_ids), err)]
    async fn get_entity_property_values(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PropertyValue>, Self::Err> {
        entity_property_queries::get_entity_property_values(
            &self.pool,
            entity_id,
            entity_type,
            property_ids,
        )
        .await
    }

    async fn task_catalog_status_option(
        &self,
        task_id: &str,
        option_id: Uuid,
    ) -> Result<PropertyOption, Self::Err> {
        property_option_queries::get_task_catalog_status_option(&self.pool, task_id, option_id)
            .await
    }

    #[tracing::instrument(skip(self), err)]
    async fn task_status_is_closed(&self, task_id: &str) -> Result<bool, Self::Err> {
        let closed = sqlx::query_scalar!(
            r#"
            SELECT task_status_is_closed(values) AS "closed!"
            FROM entity_properties
            WHERE entity_id = $1
              AND entity_type = 'TASK'
              AND property_definition_id = $2
            "#,
            task_id,
            SystemPropertyKey::STATUS_UUID,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(closed.unwrap_or(false))
    }

    #[tracing::instrument(skip(self))]
    async fn get_entity_property_value(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        property_definition_id: Uuid,
    ) -> Result<Option<PropertyValue>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT values as "values: serde_json::Value"
            FROM entity_properties
            WHERE entity_id = $1
              AND entity_type = $2
              AND property_definition_id = $3
            "#,
            entity_id,
            entity_type as EntityType,
            property_definition_id
        )
        .fetch_optional(&self.pool)
        .await?;

        entity_property_queries::decode_stored_property_value(row.and_then(|row| row.values))
    }
}
