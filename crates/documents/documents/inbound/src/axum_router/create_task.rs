//! Handler for `POST /documents/create_task`, and the create under a
//! client-chosen id that other transports use.

use super::DocumentRejection;
use axum::{Json, extract::State};
use base64::Engine;
use documents_core::adapters::DocumentAdapters;
use entity_access_core::models::{EntityAccessReceipt, MemberTeamRole};
use entity_access_core::ports::EntityAccessService;
use entity_registry_inbound::CreationPrincipalExtractor;
use macro_authorization_core::ports::MacroAuthorizationService;
use model_owner::CreationPrincipal;
use permissions_types::share_permission::access_level::{AccessLevel, EditAccessLevel};
use uuid::Uuid;
use {
    entity_access_inbound::axum_extractors::OptionalMacroUserTeamExtractorV2,
    entity_access_inbound::axum_extractors::ProjectBodyAccessLevelExtractorV2,
};

use super::DocumentRouterState;
use documents_core::create::{
    CreatedDocument, MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument,
};
use documents_core::models::{CreateTaskRequest, CreateTaskResponse, DocumentError};
use documents_core::permission_token::encode_principal_permission_token;
use documents_core::ports::DocumentService;
use documents_core::ports::create::{DocumentCreationService, TaskCreationLeases};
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
        let created = state
            .creator
            .create_markdown_text(
                &principal,
                task_document(optional_team.entity_access_receipt, None, req)?,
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
        detect_duplicates(&state, &principal, &created, task_name);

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

/// The task document `request` asks for, numbered in the caller's `team` and
/// shared with it when the request says so.
fn task_document(
    team: Option<EntityAccessReceipt<MemberTeamRole>>,
    id: Option<Uuid>,
    request: CreateTaskRequest,
) -> Result<NewMarkdownTextDocument, DocumentError> {
    let mut metadata = NewDocumentMetadata::builder(request.task_name);
    if let Some(id) = id {
        metadata = metadata.id(id);
    }
    if let Some(project_id) = request.project_id {
        metadata = metadata.project_id(project_id);
    }

    // A session that may not share gets a private task by default
    // (`CreateTaskRequest::share_with_team`) that is still numbered in its team.
    let team_id = if request.share_with_team || !agent_attribution::context::may_share() {
        team.map(|team| macro_uuid::string_to_uuid(&team.entity().entity_id))
            .transpose()
            .map_err(DocumentError::Internal)?
    } else {
        None
    };

    Ok(NewMarkdownTextDocument {
        metadata: metadata.build(),
        markdown: request.markdown.unwrap_or_default(),
        subtype: MarkdownSubtype::Task {
            property_values: request.property_values,
            pinned_property_definition_ids: request.pinned_property_definition_ids,
            // Share only when the caller is in a team and asked to.
            share_with_team: request.share_with_team && team_id.is_some(),
            team_id,
        },
    })
}

/// Start duplicate detection for a task this request created.
fn detect_duplicates<T, Svc, Auth, Adapters: DocumentAdapters>(
    state: &DocumentRouterState<T, Svc, Auth, Adapters>,
    principal: &CreationPrincipal,
    created: &CreatedDocument,
    title: String,
) {
    spawn_task_duplicate_detection(
        state.task_dedup_service.clone(),
        state.lexical_client.clone(),
        NewTask {
            document_id: created.document_id().to_string(),
            owner: principal.owner().principal_id(),
            team_id: created
                .response()
                .document_response
                .document_metadata
                .team_id,
            title,
            // Filled from lexical (embedding format) inside the spawn; defaults
            // to title-only so a failed render never embeds wrong-format text.
            markdown: EmbeddingMarkdown::empty(),
        },
    );
}

/// How [`create_task_once`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskCreateOnce {
    /// This call created the task.
    Created,
    /// An earlier call with the same id created it, for the same owner.
    Replayed,
    /// Another call with the same id is creating it now. Nothing was written;
    /// sending the create again later answers `Replayed`, or finishes the
    /// task if that call stopped part way.
    StillRunning,
}

/// Create a task under a client-chosen UUIDv7, at most once. Sending the same
/// create again (a retry whose first answer was lost) finds the task the first
/// one made and succeeds without making another, when that task belongs to the
/// same owner; any other document under the id is a conflict.
///
/// The task's content is marked ready last, after its properties are written,
/// so a ready task is a finished one and a retry is never answered with a task
/// that still lacks them. One call at a time holds the id's lease: a retry
/// that arrives while another call holds it answers
/// [`TaskCreateOnce::StillRunning`] without waiting or writing, and one that
/// finds a task left pending by a call that failed or whose process stopped
/// finishes it.
#[tracing::instrument(skip_all, fields(document_id = %id, outcome = tracing::field::Empty), err)]
pub async fn create_task_once<T, Svc, Auth, Adapters, Leases>(
    state: &DocumentRouterState<T, Svc, Auth, Adapters>,
    leases: &Leases,
    principal: &CreationPrincipal,
    team: Option<EntityAccessReceipt<MemberTeamRole>>,
    id: Uuid,
    request: CreateTaskRequest,
) -> Result<TaskCreateOnce, DocumentError>
where
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    Adapters: DocumentAdapters,
    Leases: TaskCreationLeases,
{
    if id.get_version() != Some(uuid::Version::SortRand) {
        return Err(DocumentError::BadRequest("task id must be a UUIDv7".into()));
    }
    let lease = leases
        .try_acquire(id)
        .await
        .map_err(|error| DocumentError::Internal(error.into()))?;
    let outcome = match lease {
        None => TaskCreateOnce::StillRunning,
        // Held until the create returns, so no other call resumes this task.
        Some(_lease) => {
            let title = request.task_name.clone();
            let created = state
                .creator
                .create_task_replay_safe(principal, task_document(team, Some(id), request)?)
                .await?;
            // Only the call that wrote the task's markdown has its snapshot. A
            // call that finishes a task whose markdown an earlier one wrote
            // reads as a replay and starts no duplicate detection.
            if created.initial_snapshot().is_some() {
                detect_duplicates(state, principal, &created, title);
                TaskCreateOnce::Created
            } else {
                TaskCreateOnce::Replayed
            }
        }
    };
    tracing::Span::current().record("outcome", tracing::field::debug(outcome));
    Ok(outcome)
}
