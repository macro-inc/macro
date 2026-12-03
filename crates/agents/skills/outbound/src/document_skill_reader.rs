//! Skill document capabilities backed by the owning document and access services.

use std::sync::Arc;

use documents_core::ports::DocumentService;
use lexical_client::LexicalClient;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityType,
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
};

use skills_core::{
    model::{SkillDocumentMetadata, SkillError},
    ports::SkillReader,
};

/// Reads current document facts and markdown through existing services.
pub struct DocumentSkillReader<D, A> {
    documents: Arc<D>,
    access: Arc<A>,
    lexical: Arc<LexicalClient>,
}

impl<D, A> DocumentSkillReader<D, A> {
    /// Build the adapter from the services shared by document tools.
    pub fn new(documents: Arc<D>, access: Arc<A>, lexical: Arc<LexicalClient>) -> Self {
        Self {
            documents,
            access,
            lexical,
        }
    }
}

impl<D: DocumentService, A: EntityAccessService> SkillReader for DocumentSkillReader<D, A> {
    async fn authorize(
        &self,
        user_id: &MacroUserIdStr<'_>,
        document_id: Uuid,
    ) -> Result<EntityAccessReceipt<ViewAccessLevel>, SkillError> {
        self.access
            .generate_entity_access_receipt(
                user_id,
                None,
                &document_id.to_string(),
                EntityType::Document,
            )
            .await
            .map_err(SkillError::AccessDenied)
    }

    async fn metadata(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<SkillDocumentMetadata, SkillError> {
        let document = self
            .documents
            .internal_get_basic_document(&receipt.entity().entity_id)
            .await
            .map_err(|error| SkillError::ReadFailed(error.into()))?;
        Ok(SkillDocumentMetadata {
            name: document.document_name,
            sub_type: document.sub_type,
            file_type: document.file_type,
            deleted: document.deleted_at.is_some(),
        })
    }

    async fn descriptions(
        &self,
        document_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, SkillError> {
        let ids: Vec<String> = document_ids.iter().map(Uuid::to_string).collect();
        let descriptions = self
            .documents
            .skill_descriptions(&ids)
            .await
            .map_err(|error| SkillError::ListFailed(error.into()))?;
        Ok(descriptions
            .into_iter()
            .filter_map(|(id, description)| {
                Some((Uuid::parse_str(&id).ok()?, description.as_str().to_owned()))
            })
            .collect())
    }

    async fn markdown(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<String, SkillError> {
        self.lexical
            .get_agent_markdown(&receipt.entity().entity_id)
            .await
            .map_err(SkillError::ReadFailed)
    }
}
