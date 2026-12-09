//! Reviewed tracker writes through the owning project, document and property
//! services. Authorization stays in those services and typed access receipts.

use crate::{ToolEntityCreator, tool_context::ImportedContent};
use documents_core::ports::DocumentService;
use documents_core::ports::TaskPropertiesPort;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::{EntityReference, EntityType, api::SetPropertyValue};
use shared_types::document::MAX_DOCUMENT_NAME_GRAPHEMES;
use system_properties_core::model::SystemPropertyKey;
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;
use {entity_access_core::models::EditAccessLevel, entity_access_core::ports::EntityAccessService};
use {
    import_core::ports::ImportedDocumentProperties, import_core::ports::ImportedTaskProperties,
    import_core::ports::TrackerTaskRelations,
};
use {
    project_core::models::CreateInitiativeRequest, project_core::models::InitiativeId,
    project_core::models::MAX_INITIATIVE_NAME_GRAPHEMES,
};

/// `name` cut to `max` graphemes; source trackers allow longer titles than
/// Macro, and the body links back to the full source item.
fn capped_name(name: &str, max: usize) -> String {
    name.trim().graphemes(true).take(max).collect::<String>()
}

impl ToolEntityCreator {
    #[tracing::instrument(skip_all, fields(project_id = %id), err)]
    pub(crate) async fn create_tracker_project_impl(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        let project = self
            .initiative_service
            .create_imported(
                user,
                CreateInitiativeRequest {
                    name: capped_name(name, MAX_INITIATIVE_NAME_GRAPHEMES),
                    description: Some(markdown.to_string()),
                    member_ids: None,
                    share_with_team: Some(match visibility {
                        import_core::ports::ImportVisibility::Shared => true,
                        import_core::ports::ImportVisibility::Personal => false,
                    }),
                    property_values: Vec::new(),
                    parent_folder_id: None,
                },
                activity_core::Attribution::from(&Self::creation_principal(user)),
                InitiativeId::from_uuid(id),
                crate::tool_context::imported_link_share(visibility),
            )
            .await?;
        Ok(project.id.as_uuid())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "a task carries its id, content, properties, dates and visibility"
    )]
    #[tracing::instrument(skip_all, fields(task_id = %id), err)]
    pub(crate) async fn create_tracker_task_impl(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        properties: &ImportedTaskProperties,
        dates: Option<import_core::ports::SourceDates>,
        visibility: import_core::ports::ImportVisibility,
    ) -> anyhow::Result<import_core::ports::CreatedImportTask> {
        let created = self
            .create_imported_task(
                user,
                Some(id),
                &capped_name(name, MAX_DOCUMENT_NAME_GRAPHEMES),
                ImportedContent::Markdown(markdown.to_string()),
                properties,
                None,
                dates,
                false,
                visibility,
            )
            .await;
        let initial_notice = created.as_ref().ok().and_then(|created| created.notice);
        let task = crate::import_workspace::already_created(created.map(|created| created.id), id)?;
        // A replay may have returned a document created just before a crash.
        // Apply enrichment again and keep the explicit team grant off until
        // the import domain has linked relationships successfully.
        let (_, roster) = self.team_roster(user).await;
        let notice = self
            .apply_task_properties(user, &task, properties, &roster, visibility)
            .await;
        let receipt = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                user,
                None,
                &task,
                entity_kind::EntityType::Document,
            )
            .await
            .map_err(|error| anyhow::anyhow!("no edit access to imported task: {error:?}"))?;
        self.document_service.set_team_share(receipt, false).await?;
        Ok(import_core::ports::CreatedImportTask {
            id: task,
            notice: notice.or(initial_notice),
        })
    }

    #[tracing::instrument(skip_all, fields(task_id = %id), err)]
    pub(crate) async fn link_tracker_task_impl(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        relations: &TrackerTaskRelations,
    ) -> anyhow::Result<()> {
        let principal = Self::creation_principal(user);
        let id = id.to_string();
        for (key, target, kind) in [
            (
                SystemPropertyKey::Project,
                relations.project,
                EntityType::Initiative,
            ),
            (
                SystemPropertyKey::ParentTask,
                relations.parent,
                EntityType::Task,
            ),
        ] {
            if let Some(target) = target {
                self.task_properties
                    .set_entity_property(
                        &principal,
                        &id,
                        key.uuid(),
                        Some(SetPropertyValue::EntityReference {
                            reference: EntityReference::new(target.to_string(), kind),
                        }),
                    )
                    .await?;
            }
        }
        let receipt = self
            .entity_access_service
            .generate_entity_access_receipt::<EditAccessLevel>(
                user,
                None,
                &id,
                entity_kind::EntityType::Document,
            )
            .await
            .map_err(|error| {
                anyhow::anyhow!("no edit access to imported task labels: {error:?}")
            })?;
        self.document_properties
            .apply(
                user,
                &receipt,
                &id,
                &ImportedDocumentProperties {
                    values: Vec::new(),
                    tags: relations.labels.clone(),
                },
            )
            .await;
        Ok(())
    }
}
