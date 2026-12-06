//! Handler for `POST /documents/create_task`.

use super::DocumentRejection;
use axum::{Json, extract::State};
use base64::Engine;
use documents_core::adapters::DocumentAdapters;
use entity_access_core::models::MemberTeamRole;
use entity_access_core::ports::EntityAccessService;
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use permissions_types::share_permission::access_level::{AccessLevel, EditAccessLevel};
use {
    entity_access_inbound::axum_extractors::OptionalMacroUserTeamExtractorV2,
    entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2,
};

use super::DocumentRouterState;
use documents_core::create::{MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument};
use documents_core::models::{CreateTaskRequest, CreateTaskResponse, DocumentError};
use documents_core::permission_token::encode_principal_permission_token;
use documents_core::ports::DocumentService;
use documents_core::ports::create::DocumentCreationService;
use {lexical_client::parse_markdown::EmbeddingMarkdown, task_dedup_core::models::NewTask};

use super::task_duplicates::spawn_task_duplicate_detection;

/// Creates a task document with properties and initialized markdown content in
/// one backend-owned lifecycle.
#[utoipa::path(
    tag = "document",
    post,
    path = "/documents/create_task",
    request_body = CreateTaskRequest,
    responses(
        (status = 200, body = inline(CreateTaskResponse)),
        (status = 400, body = model_error_response::ErrorResponse),
        (status = 401, body = model_error_response::ErrorResponse),
        (status = 500, body = model_error_response::ErrorResponse),
    )
)]
#[tracing::instrument(skip(state, optional_team, project))]
pub async fn create_task_handler<
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
>(
    State(state): State<DocumentRouterState<T, Svc, Auth, Adapters>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    optional_team: OptionalMacroUserTeamExtractorV2<MemberTeamRole, Svc, Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateTaskRequest, Svc, Auth>,
) -> Result<Json<CreateTaskResponse>, DocumentRejection<DocumentError>> {
    let result: Result<_, DocumentError> = async move {
        let req = project.into_inner();
        let task_name = req.task_name.clone();
        let markdown = req.markdown.clone().unwrap_or_default();

        let mut metadata = NewDocumentMetadata::builder(task_name.clone());
        if let Some(project_id) = req.project_id {
            metadata = metadata.project_id(project_id);
        }

        // A session that may not share gets a private task by default
        // (`CreateTaskRequest::share_with_team`) that is still numbered in its team.
        let team_id = if req.share_with_team || !agent_attribution::context::may_share() {
            optional_team
                .entity_access_receipt
                .map(|team| macro_uuid::string_to_uuid(&team.entity().entity_id).unwrap())
        } else {
            None
        };

        let created = state
            .creator
            .create_markdown_text(
                &principal,
                NewMarkdownTextDocument {
                    metadata: metadata.build(),
                    markdown,
                    subtype: MarkdownSubtype::Task {
                        property_values: req.property_values,
                        pinned_property_definition_ids: req.pinned_property_definition_ids,
                        share_with_team: req.share_with_team && team_id.is_some(), // we should only try and share if the user is in a team and they have share_with_team set
                        team_id,
                    },
                },
            )
            .await?;

        let task_metadata = &created.response().document_response.document_metadata;
        let document_id = created.document_id().to_string();
        let initial_snapshot = created.initial_snapshot().ok_or_else(|| {
            DocumentError::Internal(anyhow::anyhow!(
                "markdown creation did not return its initial snapshot"
            ))
        })?;
        let initial_snapshot = base64::engine::general_purpose::STANDARD.encode(initial_snapshot);
        spawn_task_duplicate_detection(
            state.task_dedup_service.clone(),
            state.lexical_client.clone(),
            NewTask {
                document_id: document_id.clone(),
                owner: principal.owner().principal_id(),
                team_id: task_metadata.team_id,
                title: task_name,
                // Filled from lexical (embedding format) inside the spawn; defaults
                // to title-only so a failed render never embeds wrong-format text.
                markdown: EmbeddingMarkdown::empty(),
            },
        );

        let token = encode_principal_permission_token(
            &principal,
            document_id.clone(),
            AccessLevel::Edit,
            &state.document_permission_jwt_secret,
        )
        .map_err(|e| {
            tracing::error!(error=?e, "failed to encode permission token");
            DocumentError::Internal(e.into())
        })?
        .into_inner();

        Ok(Json(CreateTaskResponse {
            document_id,
            document_metadata: task_metadata.metadata.clone(),
            token,
            initial_snapshot,
            team_id: task_metadata.team_id,
            team_task_id: task_metadata.team_task_id,
        }))
    }
    .await;
    result.map_err(DocumentRejection)
}
