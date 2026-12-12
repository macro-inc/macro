use properties_inbound::axum_router::{
    definitions::{ListPropertiesQuery, PropertyDefinitionResponse},
    entities::{
        BulkEntityOptionUpdateResult, BulkEntityOptionUpdateStatus, BulkEntityPropertiesRequest,
        BulkUpdateEntitiesPropertyOptionsRequest, BulkUpdateEntitiesPropertyOptionsResponse,
        BulkUpdateEntityPropertyOptionsRequest, BulkUpdateEntityPropertyOptionsResponse,
        EntityPropertiesResponse, EntityPropertyOptionSelectionResponse,
        EntityPropertyOptionUpdateRequest, EntityQueryParams, SetEntityPropertyRequest,
    },
    tags::{
        EnsureTagSetRequest, MergeTagRequest, PromoteTagRequest, TagPromotionConflictResponse,
        TagScope, TagSetResponse,
    },
};
use properties_types::api;
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    info(
        terms_of_service = "https://macro.com/terms",
    ),
    paths(
        // Property definitions
        properties_inbound::axum_router::definitions::list_properties,
        properties_inbound::axum_router::definitions::get_property_definition,
        properties_inbound::axum_router::definitions::create_property_definition,
        properties_inbound::axum_router::definitions::delete_property_definition,
        // Property options
        properties_inbound::axum_router::options::get_property_options,
        properties_inbound::axum_router::options::add_property_option,
        properties_inbound::axum_router::options::update_property_option,
        properties_inbound::axum_router::options::delete_property_option,
        properties_inbound::axum_router::tags::list_tags,
        properties_inbound::axum_router::tags::ensure_tag_set,
        properties_inbound::axum_router::tags::promote_tag,
        properties_inbound::axum_router::tags::merge_tag,
        // Entity properties
        properties_inbound::axum_router::entities::get_entity_properties,
        properties_inbound::axum_router::entities::get_bulk_entity_properties,
        properties_inbound::axum_router::entities::set_entity_property,
        properties_inbound::axum_router::entities::add_entity_property_option,
        properties_inbound::axum_router::entities::remove_entity_property_option,
        properties_inbound::axum_router::entities::bulk_update_entity_property_options,
        properties_inbound::axum_router::entities::bulk_update_entities_property_options,
        properties_inbound::axum_router::entities::delete_entity_property,
        properties_inbound::task_settings::get_task_settings,
        properties_inbound::task_settings::patch_task_settings,
        properties_inbound::status_options::create_status_option,
        properties_inbound::status_options::update_status_option,
        properties_inbound::status_options::reorder_status_options,
        properties_inbound::status_options::archive_status_option,
    ),
    components(
        schemas(
            api::CreatePropertyDefinitionRequest,
            api::CreatePropertyScope,
            api::PropertyDataType,
            api::SelectStringOption,
            api::SelectNumberOption,
            ListPropertiesQuery,
            PropertyDefinitionResponse,
            api::PropertyDefinitionWithOptionsResponse,
            EntityPropertiesResponse,
            SetEntityPropertyRequest,
            EntityQueryParams,
            BulkEntityPropertiesRequest,
            BulkUpdateEntityPropertyOptionsRequest,
            BulkUpdateEntityPropertyOptionsResponse,
            EntityPropertyOptionUpdateRequest,
            EntityPropertyOptionSelectionResponse,
            BulkUpdateEntitiesPropertyOptionsRequest,
            BulkUpdateEntitiesPropertyOptionsResponse,
            BulkEntityOptionUpdateResult,
            BulkEntityOptionUpdateStatus,
            api::SetPropertyValue,
            properties_types::EntityReference,
            api::AddPropertyOptionRequest,
            api::AddStringOptionRequest,
            api::AddNumberOptionRequest,
            api::UpdatePropertyOptionRequest,
            api::PropertyDefinitionDetailResponse,
            api::PropertyOptionResponse,
            properties_types::EntityType,
            properties_types::DataType,
            api::EntityPropertyWithDefinitionResponse,
            api::PropertyValue,
            TagScope,
            TagSetResponse,
            EnsureTagSetRequest,
            PromoteTagRequest,
            MergeTagRequest,
            TagPromotionConflictResponse,
            properties_core::task_settings::TaskSettings,
            properties_core::task_settings::TaskCompletionSettings,
            properties_core::task_settings::TaskSettingsScope,
            properties_inbound::task_settings::PatchTaskSettingsRequest,
            properties_core::status_options::CreateStatusOptionRequest,
            properties_core::status_options::UpdateStatusOptionRequest,
            properties_core::status_options::ReorderStatusOptionsRequest,
        )
    ),
    tags(
        (name = "properties service", description = "Macro Properties Service")
    )
)]
pub struct ApiDoc;
