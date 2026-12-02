//! Handler for `POST /documents/create_task`, and the task create it shares
//! with other transports.

use axum::{Json, extract::State};
use base64::Engine;
use document_sub_type::DocumentSubType;
use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use entity_access::domain::ports::EntityAccessService;
use entity_access::inbound::axum_extractors::{
    OptionalMacroUserTeamExtractorV2, ProjectBodyAccessLevelExtractorV2,
};
use entity_registry::CreationPrincipalExtractor;
use macro_authorization::MacroAuthorizationService;
use model::document::response::DocumentResponseMetadata;
use model_owner::CreationPrincipal;
use models_permissions::share_permission::access_level::{AccessLevel, EditAccessLevel};
use uuid::Uuid;

use super::DocumentRouterState;
use crate::domain::content::DocumentContentState;
use crate::domain::create::{MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument};
use crate::domain::models::{CreateTaskRequest, CreateTaskResponse, DocumentError};
use crate::domain::permission_token::encode_principal_permission_token;
use crate::domain::ports::DocumentService;
use crate::domain::ports::create::DocumentCreationService;
use task_dedup::{EmbeddingMarkdown, NewTask};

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
>(
    State(state): State<DocumentRouterState<T, Svc, Auth>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    optional_team: OptionalMacroUserTeamExtractorV2<MemberTeamRole, Svc, Auth>,
    project: ProjectBodyAccessLevelExtractorV2<EditAccessLevel, CreateTaskRequest, Svc, Auth>,
) -> Result<Json<CreateTaskResponse>, DocumentError> {
    let created = create_task(
        &state,
        &principal,
        optional_team.entity_access_receipt,
        None,
        project.into_inner(),
    )
    .await?;

    let token = encode_principal_permission_token(
        &principal,
        created.document_id.clone(),
        AccessLevel::Edit,
        &state.document_permission_jwt_secret,
    )
    .map_err(|e| {
        tracing::error!(error=?e, "failed to encode permission token");
        DocumentError::Internal(e.into())
    })?
    .into_inner();

    Ok(Json(CreateTaskResponse {
        document_id: created.document_id,
        document_metadata: created.document_metadata,
        token,
        initial_snapshot: base64::engine::general_purpose::STANDARD
            .encode(created.initial_snapshot),
        team_id: created.team_id,
        team_task_id: created.team_task_id,
    }))
}

/// A task the create use case made.
#[derive(Debug)]
pub struct CreatedTask {
    /// The task's document id.
    pub document_id: String,
    /// The task's document metadata as created.
    pub document_metadata: DocumentResponseMetadata,
    /// The snapshot its markdown was initialized from.
    pub initial_snapshot: Vec<u8>,
    /// The team the task is numbered in, if any.
    pub team_id: Option<Uuid>,
    /// The task's number in that team.
    pub team_task_id: Option<i32>,
}

/// Create a task, its properties and its markdown for `principal`, then start
/// duplicate detection. `team` is the caller's team receipt, if they have one;
/// `id` is the document id to create, or `None` for a new one. Access to
/// `request.project_id` must already be checked.
pub async fn create_task<T, Svc, Auth>(
    state: &DocumentRouterState<T, Svc, Auth>,
    principal: &CreationPrincipal,
    team: Option<EntityAccessReceipt<MemberTeamRole>>,
    id: Option<Uuid>,
    request: CreateTaskRequest,
) -> Result<CreatedTask, DocumentError>
where
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let task_name = request.task_name.clone();
    let markdown = request.markdown.unwrap_or_default();

    let mut metadata = NewDocumentMetadata::builder(task_name.clone());
    if let Some(id) = id {
        metadata = metadata.id(id);
    }
    if let Some(project_id) = request.project_id {
        metadata = metadata.project_id(project_id);
    }

    // A session that may not share gets a private task by default
    // (`CreateTaskRequest::share_with_team`) that is still numbered in its team.
    let team_id = if request.share_with_team || !agent_correlation::context::may_share() {
        team.map(|team| macro_uuid::string_to_uuid(&team.entity().entity_id))
            .transpose()
            .map_err(DocumentError::Internal)?
    } else {
        None
    };

    let created = state
        .creator
        .create_markdown_text(
            principal,
            NewMarkdownTextDocument {
                metadata: metadata.build(),
                markdown,
                subtype: MarkdownSubtype::Task {
                    property_values: request.property_values,
                    pinned_property_definition_ids: request.pinned_property_definition_ids,
                    // Share only when the caller is in a team and asked to.
                    share_with_team: request.share_with_team && team_id.is_some(),
                    team_id,
                },
            },
        )
        .await?;

    let task_metadata = &created.response().document_response.document_metadata;
    let document_id = created.document_id().to_string();
    let initial_snapshot = created
        .initial_snapshot()
        .ok_or_else(|| {
            DocumentError::Internal(anyhow::anyhow!(
                "markdown creation did not return its initial snapshot"
            ))
        })?
        .to_vec();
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

    Ok(CreatedTask {
        document_id,
        document_metadata: task_metadata.metadata.clone(),
        initial_snapshot,
        team_id: task_metadata.team_id,
        team_task_id: task_metadata.team_task_id,
    })
}

/// How [`create_task_once`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskCreateOnce {
    /// This call created the task.
    Created,
    /// An earlier call with the same id created it, for the same owner.
    Replayed,
}

/// How long a replay waits for the create it repeats to finish, and how often
/// it looks.
const REPLAY_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
const REPLAY_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// Create a task under a client-chosen UUIDv7, at most once. Sending the same
/// create again (a retry whose first answer was lost) finds the task the first
/// one made and succeeds without making another, when that task belongs to the
/// same owner; any other document under the id is a conflict.
///
/// A retry can arrive while the first create is still running: its row exists
/// but its markdown is not ready, and it may yet fail and be removed. The
/// retry waits for it, up to [`REPLAY_WAIT`]: success once its content is
/// ready (the property writes after that never fail it), a conflict when it is
/// gone, and an internal error, which leaves the id usable, when it is still
/// running.
#[tracing::instrument(skip_all, fields(document_id = %id, replay_polls = tracing::field::Empty), err)]
pub async fn create_task_once<T, Svc, Auth>(
    state: &DocumentRouterState<T, Svc, Auth>,
    principal: &CreationPrincipal,
    team: Option<EntityAccessReceipt<MemberTeamRole>>,
    id: Uuid,
    request: CreateTaskRequest,
) -> Result<TaskCreateOnce, DocumentError>
where
    T: DocumentService + DocumentCreationService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    if id.get_version() != Some(uuid::Version::SortRand) {
        return Err(DocumentError::BadRequest("task id must be a UUIDv7".into()));
    }
    let conflict = match create_task(state, principal, team, Some(id), request).await {
        Ok(_) => return Ok(TaskCreateOnce::Created),
        Err(DocumentError::Conflict(conflict)) => conflict,
        Err(error) => return Err(error),
    };
    let deadline = tokio::time::Instant::now() + REPLAY_WAIT;
    let mut polls = 0u32;
    let outcome = loop {
        let existing = match state
            .service
            .internal_get_basic_document(&id.to_string())
            .await
        {
            Ok(existing) => existing,
            // A session without a document: an earlier create that failed and
            // was cleaned up. The id can't be reused.
            Err(DocumentError::NotFound(_)) => break Err(DocumentError::Conflict(conflict)),
            Err(error) => break Err(error),
        };
        let replayable = existing.owner == principal.owner()
            && existing.sub_type == Some(DocumentSubType::Task)
            && existing.deleted_at.is_none();
        if !replayable {
            break Err(DocumentError::Conflict(conflict));
        }
        let content = state.service.get_document_content(&existing).await?;
        if content.state != DocumentContentState::Pending {
            tracing::info!("task create replayed");
            break Ok(TaskCreateOnce::Replayed);
        }
        if tokio::time::Instant::now() >= deadline {
            break Err(DocumentError::Internal(anyhow::anyhow!(
                "an earlier create of this task is still running"
            )));
        }
        polls += 1;
        tokio::time::sleep(REPLAY_POLL).await;
    };
    tracing::Span::current().record("replay_polls", polls);
    outcome
}
