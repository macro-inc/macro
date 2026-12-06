use super::{
    AnyPrincipal, EntityAccessService, MacroAuthorizationExtractor, MacroAuthorizationService,
    MessageHttpError, MessagesRouterState, receipt_with_sender,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use messages_core::block_reactions::DocumentBlockReactions;
use serde::Deserialize;

/// Set the caller's membership in one emoji reaction group.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct DocumentBlockReactionInput {
    /// Reaction emoji.
    pub emoji: String,
    /// Add when true and remove when false.
    pub add: bool,
}

#[utoipa::path(
    operation_id = "list_document_block_reactions",
    get,
    path = "/messages/document/{parent_id}/block-reactions",
    params(("parent_id" = String, Path)),
    responses((status = 200, body = Vec<DocumentBlockReactions>), (status = 403), (status = 404))
)]
/// List the reactions on all blocks of a markdown document.
pub async fn list<A: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(document_id): Path<String>,
) -> Result<Json<Vec<DocumentBlockReactions>>, MessageHttpError> {
    let access = receipt_with_sender(
        state.access.as_ref(),
        &user,
        "document",
        &document_id,
        false,
    )
    .await?;
    Ok(Json(state.block_reactions.list(access).await?))
}

#[utoipa::path(
    operation_id = "react_to_document_block",
    post,
    path = "/messages/document/{parent_id}/block-reactions/{block_id}",
    params(("parent_id" = String, Path), ("block_id" = String, Path)),
    request_body = DocumentBlockReactionInput,
    responses((status = 204), (status = 400), (status = 403), (status = 404))
)]
/// Add or remove the caller's reaction to a markdown block.
pub async fn react<A: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path((document_id, block_id)): Path<(String, String)>,
    Json(input): Json<DocumentBlockReactionInput>,
) -> Result<StatusCode, MessageHttpError> {
    let access = receipt_with_sender(
        state.access.as_ref(),
        &user,
        "document",
        &document_id,
        false,
    )
    .await?;
    state
        .block_reactions
        .react(access, block_id, input.emoji, input.add)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    operation_id = "clear_document_block_reactions",
    delete,
    path = "/messages/document/{parent_id}/block-reactions/{block_id}",
    params(("parent_id" = String, Path), ("block_id" = String, Path)),
    responses((status = 204), (status = 400), (status = 403), (status = 404))
)]
/// Remove all reactions from a markdown block.
pub async fn clear<A: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path((document_id, block_id)): Path<(String, String)>,
) -> Result<StatusCode, MessageHttpError> {
    let access = receipt_with_sender(
        state.access.as_ref(),
        &user,
        "document",
        &document_id,
        false,
    )
    .await?;
    state.block_reactions.clear(access, block_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
