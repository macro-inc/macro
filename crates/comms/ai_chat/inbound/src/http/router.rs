//! Axum router builders and HTTP handlers for the chat API.

use std::sync::Arc;

use ai_toolset::tool_object::UserToolResponse;
use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    routing::{delete, get, post, put},
};
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::ChatAccessLevelExtractor;
use permissions_types::share_permission::SharePermissionV2;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;
use serde::{Deserialize, Serialize};
use shared_types::response::StringIDResponse;
use utoipa::ToSchema;
use {
    entity_access_core::models::AccessError, entity_access_core::models::EditAccessLevel,
    entity_access_core::models::OwnerAccessLevel, entity_access_core::models::ViewAccessLevel,
};
use {entity_registry_core::NonUserOwners, entity_registry_inbound::CreationPrincipalExtractor};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

use crate::error_response::Result;
use crate::http::extractors::UserPermissionsState;
use ai_chat_core::models::{ChatErr, CreateChatArgs, GetChatResponse, PatchChatArgs};
use ai_chat_core::ports::ChatService;

/// Shared state for the chat router, wrapping a [`ChatService`] implementation,
/// an [`EntityAccessService`] for entity authorization, a
/// [`MacroAuthorizationService`] for caller authentication, a
/// [`UserRolesAndPermissionsService`] for model-entitlement lookups, and the
/// [`NonUserOwners`] gate deciding whether a team bot with no acting user may
/// own the chats it creates.
pub struct ChatRouterState<S, Svc, Auth, P> {
    inner: Arc<S>,
    access_service: Arc<Svc>,
    authorization_state: MacroAuthorizationState<Auth>,
    permissions_state: UserPermissionsState<P>,
    non_user_owners: NonUserOwners,
}

impl<S, Svc, Auth, P> Clone for ChatRouterState<S, Svc, Auth, P> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            access_service: Arc::clone(&self.access_service),
            authorization_state: self.authorization_state.clone(),
            permissions_state: self.permissions_state.clone(),
            non_user_owners: self.non_user_owners,
        }
    }
}

impl<S, Svc, Auth, P> FromRef<ChatRouterState<S, Svc, Auth, P>> for Arc<Svc> {
    fn from_ref(state: &ChatRouterState<S, Svc, Auth, P>) -> Self {
        state.access_service.clone()
    }
}

impl<S, Svc, Auth, P> FromRef<ChatRouterState<S, Svc, Auth, P>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &ChatRouterState<S, Svc, Auth, P>) -> Self {
        state.authorization_state.clone()
    }
}

impl<S, Svc, Auth, P> FromRef<ChatRouterState<S, Svc, Auth, P>> for UserPermissionsState<P> {
    fn from_ref(state: &ChatRouterState<S, Svc, Auth, P>) -> Self {
        state.permissions_state.clone()
    }
}

impl<S, Svc, Auth, P> FromRef<ChatRouterState<S, Svc, Auth, P>> for NonUserOwners {
    fn from_ref(state: &ChatRouterState<S, Svc, Auth, P>) -> Self {
        state.non_user_owners
    }
}

impl<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
> ChatRouterState<S, Svc, Auth, P>
{
    /// Create a new [`ChatRouterState`] from a service, access service,
    /// authorization state, roles-and-permissions service, and the gate for
    /// chats owned by a team bot.
    pub fn new(
        service: S,
        access_service: Svc,
        authorization_state: MacroAuthorizationState<Auth>,
        permissions_service: Arc<P>,
        non_user_owners: NonUserOwners,
    ) -> Self {
        Self {
            inner: Arc::new(service),
            access_service: Arc::new(access_service),
            authorization_state,
            permissions_state: UserPermissionsState(permissions_service),
            non_user_owners,
        }
    }
}

/// Build the router for the `POST /` create-chat route.
///
/// This is separated so that DCS can apply different middleware
/// (e.g. quota checks) without `ensure_chat_exists`.
pub fn chat_create_router<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
    T: Send + Sync + 'static,
>(
    state: ChatRouterState<S, Svc, Auth, P>,
) -> Router<T> {
    Router::new()
        .route("/", post(create_chat_handler::<S, Svc, Auth, P>))
        .with_state(state)
}

/// Build the router for the read-only `GET /{chat_id}` view route.
///
/// Separated from [`chat_id_router`] so callers can apply
/// `ensure_chat_exists` without also requiring a real authenticated user:
/// the [`ChatAccessLevelExtractor`] already grants `ViewAccessLevel` to
/// anonymous callers when the chat has public-link view sharing enabled,
/// so gating this route on authentication would 401 legitimate public-link
/// viewers before the extractor ever runs.
pub fn chat_view_router<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
    T: Send + Sync + 'static,
>(
    state: ChatRouterState<S, Svc, Auth, P>,
) -> Router<T> {
    Router::new()
        .route("/{chat_id}", get(get_chat_handler::<S, Svc, Auth, P>))
        .with_state(state)
}

/// Build the router for the remaining, owner/editor-only `/{chat_id}` routes.
///
/// These routes require `ensure_chat_exists` middleware to populate
/// `ChatBasic` in extensions before the [`ChatAccessLevelExtractor`] runs.
pub fn chat_id_router<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
    T: Send + Sync + 'static,
>(
    state: ChatRouterState<S, Svc, Auth, P>,
) -> Router<T> {
    Router::new()
        .route(
            "/{chat_id}",
            delete(delete_chat_handler::<S, Svc, Auth, P>)
                .patch(patch_chat_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/permanent",
            delete(permanently_delete_chat_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/copy",
            post(copy_chat_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/revert_delete",
            put(revert_delete_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/permissions",
            get(get_chat_permissions_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/tool/update",
            post(update_tool_call_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/tool/response/update",
            post(update_tool_response_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/tool/call",
            post(call_tool_handler::<S, Svc, Auth, P>),
        )
        .route(
            "/{chat_id}/tool/reject",
            post(reject_tool_call_handler::<S, Svc, Auth, P>),
        )
        .with_state(state)
}

/// Request body for creating a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateChatRequest {
    /// Optional name for the chat.
    pub name: Option<String>,
    /// Optional project to associate the chat with.
    pub project_id: Option<String>,
}

#[utoipa::path(
    post,
    path = "/chats",
    tag = "chats",
    operation_id = "create_chat",
    responses(
        (status = 200, body = StringIDResponse),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// Create a new chat.
#[tracing::instrument(skip(state, req), err(Debug))]
pub async fn create_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    CreationPrincipalExtractor { principal, .. }: CreationPrincipalExtractor<Auth>,
    Json(req): Json<CreateChatRequest>,
) -> Result<Json<StringIDResponse>> {
    let id = state
        .inner
        .create(
            principal.owner(),
            CreateChatArgs {
                name: req.name.unwrap_or_else(|| "New Chat".to_string()),
                project_id: req.project_id,
            },
        )
        .await?;

    Ok(Json(StringIDResponse { id }))
}

#[utoipa::path(
    get,
    path = "/chats/{chat_id}",
    tag = "chats",
    operation_id = "get_chat",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    responses(
        (status = 200, body = GetChatResponse),
        (status = 401, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
/// Get a chat by ID with messages and web citations.
#[tracing::instrument(skip(state, access), fields(chat_id = %chat_id), err(Debug))]
pub async fn get_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<Json<GetChatResponse>> {
    let response = state.inner.get_chat(access.entity_access_receipt).await?;

    Ok(Json(response))
}

#[utoipa::path(
    delete,
    path = "/chat/{chat_id}",
    tag = "chats",
    operation_id = "delete_chat",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    responses(
        (status = 200),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Soft-delete a chat.
#[tracing::instrument(skip(state, access), fields(chat_id = %chat_id), err(Debug))]
pub async fn delete_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<StatusCode> {
    state.inner.delete(access.entity_access_receipt).await?;
    Ok(StatusCode::OK)
}

#[utoipa::path(
    delete,
    path = "/chat/{chat_id}/permanent",
    tag = "chats",
    operation_id = "permanently_delete_chat",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    responses(
        (status = 200),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Permanently delete a chat and all associated data.
#[tracing::instrument(skip(state, access, principal), fields(chat_id = %chat_id), err(Debug))]
pub async fn permanently_delete_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    principal: macro_authorization_inbound::MacroAuthorizationExtractor<
        Auth,
        macro_authorization_inbound::AnyPrincipal,
    >,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<StatusCode> {
    // An account manager may not: it can't be undone.
    if macro_authorization_inbound::refuse_account_manager_principal(&principal.authorization)
        .is_err()
    {
        return Err(ChatErr::Access(AccessError::UnauthorizedWithMessage(
            macro_authorization_inbound::ACCOUNT_MANAGER_REFUSAL,
        ))
        .into());
    }
    state
        .inner
        .permanently_delete(access.entity_access_receipt)
        .await?;
    Ok(StatusCode::OK)
}

/// Request body for patching a chat.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PatchChatRequest {
    /// New name for the chat.
    pub name: Option<String>,
    /// New project ID for the chat. Empty string clears the project.
    pub project_id: Option<String>,
    /// Share permission updates.
    pub share_permission:
        Option<permissions_types::share_permission::UpdateSharePermissionRequestV2>,
}

#[utoipa::path(
    patch,
    path = "/chat/{chat_id}",
    tag = "chats",
    operation_id = "patch_chat",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    responses(
        (status = 200),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Patch a chat's name, project, or share permissions.
#[tracing::instrument(skip(state, access, principal, req), fields(chat_id = %chat_id), err(Debug))]
pub async fn patch_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    principal: macro_authorization_inbound::MacroAuthorizationExtractor<
        Auth,
        macro_authorization_inbound::AnyPrincipal,
    >,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
    Json(req): Json<PatchChatRequest>,
) -> Result<StatusCode> {
    // A public link outlasts an account manager's access and reaches anybody.
    if req
        .share_permission
        .as_ref()
        .is_some_and(|share| share.opens_public_link())
        && macro_authorization_inbound::refuse_account_manager_principal(&principal.authorization)
            .is_err()
    {
        return Err(ChatErr::Access(AccessError::UnauthorizedWithMessage(
            macro_authorization_inbound::ACCOUNT_MANAGER_REFUSAL,
        ))
        .into());
    }
    // A scoped session shares nothing; this route's path can't say whether
    // its body does.
    agent_attribution::context::refuse_sharing(req.share_permission.is_some()).map_err(|_| {
        ChatErr::Access(AccessError::UnauthorizedWithMessage(
            agent_attribution::context::SharingRefused::MESSAGE,
        ))
    })?;
    state
        .inner
        .patch(
            access.entity_access_receipt,
            PatchChatArgs {
                name: req.name,
                project_id: req.project_id,
                share_permission: req.share_permission,
            },
        )
        .await?;

    Ok(StatusCode::OK)
}

#[utoipa::path(
    post,
    path = "/chats/{chat_id}/copy",
    tag = "chats",
    operation_id = "copy_chat",
    params(("chat_id" = String, Path, description = "ID of the chat to copy")),
    responses(
        (status = 200, body = StringIDResponse),
        (status = 401, body = String),
        (status = 404, body = String),
        (status = 500, body = String),
    )
)]
/// Copy a chat and its messages into a new chat.
#[tracing::instrument(skip(state, access), fields(chat_id = %chat_id), err(Debug))]
pub async fn copy_chat_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<ViewAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<Json<StringIDResponse>> {
    let id = state.inner.copy_chat(access.entity_access_receipt).await?;
    Ok(Json(StringIDResponse { id }))
}

#[utoipa::path(
    put,
    path = "/chats/{chat_id}/revert_delete",
    tag = "chats",
    operation_id = "revert_delete_chat",
    params(("chat_id" = String, Path, description = "ID of the chat to restore")),
    responses(
        (status = 200),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Revert a soft-deleted chat.
#[tracing::instrument(skip(state, access), fields(chat_id = %chat_id), err(Debug))]
pub async fn revert_delete_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<StatusCode> {
    state
        .inner
        .revert_delete(access.entity_access_receipt)
        .await?;
    Ok(StatusCode::OK)
}

/// Response body for get chat permissions.
#[derive(Debug, serde::Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GetChatPermissionsResponse {
    /// The share permissions for the chat.
    pub permissions: SharePermissionV2,
}

#[utoipa::path(
    get,
    path = "/chats/{chat_id}/permissions",
    tag = "chats",
    operation_id = "get_chat_permissions",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    responses(
        (status = 200, body = GetChatPermissionsResponse),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Get the share permissions for a chat.
#[tracing::instrument(skip(state, access), fields(chat_id = %chat_id), err(Debug))]
pub async fn get_chat_permissions_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<EditAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
) -> Result<Json<GetChatPermissionsResponse>> {
    let permissions = state
        .inner
        .get_permissions(access.entity_access_receipt)
        .await?;
    Ok(Json(GetChatPermissionsResponse { permissions }))
}

// --- Tool handlers ---

/// Request body for updating a tool call's arguments.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateToolCallRequest {
    /// The message ID containing the tool call.
    pub message_id: String,
    /// The tool call ID to update.
    pub tool_call_id: String,
    /// The new arguments for the tool call.
    pub args: serde_json::Value,
}

/// Request body for updating a tool response.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateToolResponseRequest {
    /// The message ID containing the tool response.
    pub message_id: String,
    /// The tool call ID whose response should be updated.
    pub tool_call_id: String,
    /// The new user tool response.
    pub response: UserToolResponse<serde_json::Value>,
}

/// Request body for executing a pending tool call.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CallToolRequest {
    /// The message ID containing the tool call.
    pub message_id: String,
    /// The tool call ID to execute.
    pub tool_call_id: String,
    /// Optional updated arguments. Uses original args if omitted.
    pub args: Option<serde_json::Value>,
}

/// Response body for a successful tool call.
#[derive(Debug, Serialize, ToSchema)]
pub struct CallToolResponse {
    /// The tool execution result.
    pub result: serde_json::Value,
}

/// Request body for rejecting a pending tool call.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RejectToolCallRequest {
    /// The message ID containing the tool call.
    pub message_id: String,
    /// The tool call ID to reject.
    pub tool_call_id: String,
}

#[utoipa::path(
    post,
    path = "/chats/{chat_id}/tool/update",
    tag = "chats",
    operation_id = "update_tool_call",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    request_body = UpdateToolCallRequest,
    responses(
        (status = 200, description = "Tool call args updated"),
        (status = 400, body = String, description = "Validation failed"),
        (status = 404, body = String, description = "Tool call not found"),
        (status = 500, body = String),
    )
)]
/// Update a tool call's arguments after validation.
#[tracing::instrument(
    skip(state, access, req),
    fields(chat_id = %chat_id, message_id = %req.message_id, tool_call_id = %req.tool_call_id),
    err(Debug)
)]
pub async fn update_tool_call_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
    Json(req): Json<UpdateToolCallRequest>,
) -> Result<StatusCode> {
    state
        .inner
        .update_tool_call(
            access.entity_access_receipt,
            &req.message_id,
            &req.tool_call_id,
            req.args,
        )
        .await?;
    Ok(StatusCode::OK)
}

#[utoipa::path(
    post,
    path = "/chats/{chat_id}/tool/response/update",
    tag = "chats",
    operation_id = "update_tool_response",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    request_body = UpdateToolResponseRequest,
    responses(
        (status = 200, description = "Tool response updated"),
        (status = 404, body = String, description = "Tool call not found"),
        (status = 500, body = String),
    )
)]
/// Update a tool response.
#[tracing::instrument(
    skip(state, access, req),
    fields(chat_id = %chat_id, message_id = %req.message_id, tool_call_id = %req.tool_call_id),
    err(Debug)
)]
pub async fn update_tool_response_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
    Json(req): Json<UpdateToolResponseRequest>,
) -> Result<StatusCode> {
    state
        .inner
        .update_tool_response(
            access.entity_access_receipt,
            &req.message_id,
            &req.tool_call_id,
            req.response,
        )
        .await?;
    Ok(StatusCode::OK)
}

#[utoipa::path(
    post,
    path = "/chats/{chat_id}/tool/call",
    tag = "chats",
    operation_id = "call_tool",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    request_body = CallToolRequest,
    responses(
        (status = 200, body = CallToolResponse, description = "Tool executed successfully"),
        (status = 400, body = String, description = "Validation or execution failed"),
        (status = 404, body = String, description = "Tool call not found"),
        (status = 500, body = String),
    )
)]
/// Execute a pending tool call, optionally with updated arguments.
#[tracing::instrument(
    skip(state, access, req),
    fields(chat_id = %chat_id, message_id = %req.message_id, tool_call_id = %req.tool_call_id),
    err(Debug)
)]
pub async fn call_tool_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
    Json(req): Json<CallToolRequest>,
) -> Result<Json<CallToolResponse>> {
    let result = state
        .inner
        .call_tool(
            access.entity_access_receipt,
            &req.message_id,
            &req.tool_call_id,
            req.args,
        )
        .await?;
    Ok(Json(CallToolResponse { result }))
}

#[utoipa::path(
    post,
    path = "/chats/{chat_id}/tool/reject",
    tag = "chats",
    operation_id = "reject_tool_call",
    params(("chat_id" = String, Path, description = "ID of the chat")),
    request_body = RejectToolCallRequest,
    responses(
        (status = 200, description = "Tool call rejected"),
        (status = 404, body = String, description = "Tool call not found"),
        (status = 500, body = String),
    )
)]
/// Reject a pending tool call.
#[tracing::instrument(
    skip(state, access, req),
    fields(chat_id = %chat_id, message_id = %req.message_id, tool_call_id = %req.tool_call_id),
    err(Debug)
)]
pub async fn reject_tool_call_handler<
    S: ChatService,
    Svc: EntityAccessService,
    Auth: MacroAuthorizationService,
    P: UserRolesAndPermissionsService,
>(
    access: ChatAccessLevelExtractor<OwnerAccessLevel, Svc, Auth>,
    State(state): State<ChatRouterState<S, Svc, Auth, P>>,
    Path(chat_id): Path<String>,
    Json(req): Json<RejectToolCallRequest>,
) -> Result<StatusCode> {
    state
        .inner
        .reject_tool_call(
            access.entity_access_receipt,
            &req.message_id,
            &req.tool_call_id,
        )
        .await?;
    Ok(StatusCode::OK)
}
