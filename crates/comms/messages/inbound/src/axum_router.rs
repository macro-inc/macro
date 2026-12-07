use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use messages_core::{api::MessageServiceApi, models::*, ports::*};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;
use {
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityType,
    entity_access_core::models::RequiredPermission, entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::models::CredentialOrigin,
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AnyPrincipal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};

/// Composition state for shared messages.
pub struct MessagesRouterState<A, Auth> {
    /// Shared message domain service.
    pub service: Arc<dyn MessageServiceApi>,
    /// Existing parent access boundary.
    pub access: Arc<A>,
    /// Authentication state.
    pub authorization: MacroAuthorizationState<Auth>,
}

impl<A, Auth> Clone for MessagesRouterState<A, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            access: self.access.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<A, Auth> FromRef<MessagesRouterState<A, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &MessagesRouterState<A, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Routes mounted at `/messages` by the service composition root.
pub fn router<A, Auth, S>(state: MessagesRouterState<A, Auth>) -> Router<S>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService + Send + Sync + 'static,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{parent_type}/{parent_id}",
            get(timeline::<A, Auth>).post(create::<A, Auth>),
        )
        .route(
            "/{parent_type}/{parent_id}/timeline",
            get(timeline_entries::<A, Auth>),
        )
        .route(
            "/{parent_type}/{parent_id}/items/{id}",
            get(get_message::<A, Auth>)
                .patch(edit::<A, Auth>)
                .delete(delete_message::<A, Auth>),
        )
        .route(
            "/{parent_type}/{parent_id}/items/{id}/reactions",
            post(react::<A, Auth>),
        )
        .route(
            "/{parent_type}/{parent_id}/threads/{id}",
            get(get_thread::<A, Auth>)
                .patch(patch_thread::<A, Auth>)
                .delete(delete_thread::<A, Auth>),
        )
        .route("/{parent_type}/{parent_id}/typing", post(typing::<A, Auth>))
        .route(
            "/{parent_type}/{parent_id}/legacy/{legacy_id}",
            get(legacy::<A, Auth>),
        )
        .with_state(state)
}

/// Query selection encoded as JSON to retain structured cursor and root ID types.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct TimelineQuery {
    /// Serialized MessageTimelineQuery; absent selects the latest roots.
    pub selection: Option<String>,
}

impl TimelineQuery {
    fn selection(&self) -> Result<MessageTimelineQuery, MessageError> {
        self.selection
            .as_deref()
            .map(serde_json::from_str::<MessageTimelineQuery>)
            .transpose()
            .map_err(|_| MessageError::Invalid("invalid timeline query"))
            .map(Option::unwrap_or_default)
    }
}

#[utoipa::path(operation_id = "message_timeline", get, path = "/messages/{parent_type}/{parent_id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), TimelineQuery), responses((status = 200, body = MessagePage)))]
/// Read a bounded timeline with lazy thread previews.
pub async fn timeline<A: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<MessagePage>, MessageHttpError> {
    let query = query.selection()?;
    Ok(Json(
        state
            .service
            .timeline(receipt(state.access.as_ref(), &user, &path).await?, query)
            .await?,
    ))
}

#[utoipa::path(operation_id = "message_timeline_entries", get, path = "/messages/{parent_type}/{parent_id}/timeline", params(("parent_type" = String, Path), ("parent_id" = String, Path), TimelineQuery), responses((status = 200, body = MessageTimelinePage)))]
/// Read a bounded window of messages and the parent's activity, ordered by the server.
pub async fn timeline_entries<A: EntityAccessService, Auth: MacroAuthorizationService>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<MessageTimelinePage>, MessageHttpError> {
    let query = query.selection()?;
    Ok(Json(
        state
            .service
            .timeline_entries(receipt(state.access.as_ref(), &user, &path).await?, query)
            .await?,
    ))
}

/// Parent path shared by every operation.
#[derive(Debug, Deserialize)]
pub struct ParentPath {
    /// Parent entity type.
    pub parent_type: String,
    /// Parent entity id.
    pub parent_id: String,
    /// Message or root id for item routes.
    pub id: Option<Uuid>,
    /// Historical numeric id for link resolution.
    pub legacy_id: Option<i64>,
}

/// HTTP failure mapping; business decisions are made by the domain service.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct MessageHttpError(MessageError);
impl From<MessageError> for MessageHttpError {
    fn from(value: MessageError) -> Self {
        Self(value)
    }
}
impl IntoResponse for MessageHttpError {
    fn into_response(self) -> Response {
        let (status, message) = match self.0 {
            MessageError::NotFound => (StatusCode::NOT_FOUND, "message or parent not found"),
            MessageError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            MessageError::Invalid(message) => (StatusCode::BAD_REQUEST, message),
            MessageError::Conflict => (StatusCode::CONFLICT, "message id already exists"),
            MessageError::Contended(error) => {
                tracing::warn!(error=?error, "channel sequence is contended");
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "conversation is busy; retry the request",
                )
            }
            MessageError::Repository(error) => {
                tracing::error!(error=?error, "message request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "message operation failed",
                )
            }
        };
        let mut response =
            (status, Json(serde_json::json!({ "message": message }))).into_response();
        if status == StatusCode::SERVICE_UNAVAILABLE {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}

async fn receipt<P: RequiredPermission, A: EntityAccessService, Auth: MacroAuthorizationService>(
    access: &A,
    user: &MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    path: &ParentPath,
) -> Result<EntityAccessReceipt<P>, MessageHttpError> {
    receipt_with_sender(access, user, path, false).await
}

async fn receipt_with_sender<
    P: RequiredPermission,
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: &A,
    user: &MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    path: &ParentPath,
    as_sender: bool,
) -> Result<EntityAccessReceipt<P>, MessageHttpError> {
    let parent = MessageParent::parse(&path.parent_type, &path.parent_id)
        .map_err(|_| MessageError::Invalid("invalid message parent"))?;
    let kind = match parent {
        MessageParent::Channel(_) => EntityType::Channel,
        MessageParent::Document(_) => EntityType::Document,
        MessageParent::Initiative(_) => EntityType::Initiative,
        MessageParent::CrmCompany(_) => EntityType::CrmCompany,
        MessageParent::CrmContact(_) => EntityType::CrmContact,
        MessageParent::Call(_) => EntityType::Call,
    };
    use {
        entity_access_inbound::axum_extractors::message_sender_entity_access_receipt,
        entity_access_inbound::axum_extractors::principal_entity_access_receipt,
    };
    let receipt = async {
        // A merged company's or contact's discussion moved with it, so its old
        // id reads and writes the discussion of the record it was merged into.
        let parent_id = access.current_entity_id(&path.parent_id, kind).await?;
        if as_sender {
            message_sender_entity_access_receipt::<P>(access, &user.authorization, &parent_id, kind)
                .await
        } else {
            principal_entity_access_receipt::<P>(access, &user.authorization, &parent_id, kind)
                .await
        }
    };
    receipt.await.map_err(|error| match error {
        entity_access_core::models::AccessError::Unavailable(error)
        | entity_access_core::models::AccessError::Internal(error) => {
            MessageError::Repository(error).into()
        }
        _ => MessageError::Forbidden.into(),
    })
}

fn path_id(path: &ParentPath) -> Result<Uuid, MessageHttpError> {
    path.id
        .ok_or_else(|| MessageError::Invalid("message id required").into())
}

#[utoipa::path(operation_id = "entity_message_create", post, path = "/messages/{parent_type}/{parent_id}", params(("parent_type" = String, Path), ("parent_id" = String, Path)), request_body = PostMessage, responses((status = 200, body = Message), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Create a root message or reply.
pub async fn create<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Json(mut input): Json<PostMessage>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    ensure_policy_fits_parent(&path, &input)?;
    input.attribution = sender_attribution(&user.authorization);
    Ok(Json(
        state
            .service
            .post(
                receipt_with_sender(state.access.as_ref(), &user, &path, true).await?,
                input,
            )
            .await?,
    ))
}

/// A caller may quiet only a channel message. Discussion delivery on other
/// parents also grants mentioned people access, which a quieter policy would
/// skip, so they take only the default.
fn ensure_policy_fits_parent(
    path: &ParentPath,
    input: &PostMessage,
) -> Result<(), MessageHttpError> {
    let is_channel = matches!(
        MessageParent::parse(&path.parent_type, &path.parent_id),
        Ok(MessageParent::Channel(_))
    );
    if is_channel || input.notification_policy == PostMessageNotificationPolicy::Default {
        return Ok(());
    }
    Err(MessageError::Invalid("notification_policy applies only to channel messages").into())
}

/// How a new message's signed agent attribution labels it: with the client a
/// user drives the agent through, when the credential names one.
/// Only a user credential carries one; it is set only alongside `agent_id`.
pub fn sender_attribution(principal: &MacroAuthorization) -> MessageAttribution {
    if let MacroAuthorization::User(user) = principal
        && let CredentialOrigin::AccountManager(credential) = &user.origin
    {
        return MessageAttribution::AccountManager {
            manager_user_id: credential.manager_user_id.as_ref().to_owned(),
        };
    }

    let via = match principal {
        MacroAuthorization::User(user) => user.agent_via.as_ref(),
        MacroAuthorization::Bot(_)
        | MacroAuthorization::Harness(_)
        | MacroAuthorization::Internal(_) => None,
    };
    match via {
        Some(client) => MessageAttribution::ActingUserVia {
            client: client.clone(),
        },
        None => MessageAttribution::ActingUser,
    }
}

#[utoipa::path(operation_id = "entity_message_get_message", get, path = "/messages/{parent_type}/{parent_id}/items/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path)), responses((status = 200, body = Message)))]
/// Resolve a message within its parent.
pub async fn get_message<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .get(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
            )
            .await?,
    ))
}

#[utoipa::path(operation_id = "entity_message_edit", patch, path = "/messages/{parent_type}/{parent_id}/items/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path)), request_body = MessagePatch, responses((status = 200, body = Message), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Edit an owned message.
pub async fn edit<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Json(input): Json<MessagePatch>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .patch(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
                input,
            )
            .await?,
    ))
}

/// Mutation nonce echoed to realtime listeners.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct NonceQuery {
    /// Client nonce.
    pub nonce: Option<String>,
}

#[utoipa::path(operation_id = "entity_message_delete_message", delete, path = "/messages/{parent_type}/{parent_id}/items/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path), NonceQuery), responses((status = 200, body = Message), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Tombstone one message; deleting a discussion's root deletes the discussion.
pub async fn delete_message<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Query(query): Query<NonceQuery>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .delete(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
                query.nonce,
            )
            .await?,
    ))
}

/// Reaction mutation for the authenticated user.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReactionInput {
    /// Emoji.
    pub emoji: String,
    /// Add when true, remove when false.
    pub add: bool,
    /// Client nonce.
    pub nonce: Option<String>,
}

#[utoipa::path(operation_id = "entity_message_react", post, path = "/messages/{parent_type}/{parent_id}/items/{id}/reactions", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path)), request_body = ReactionInput, responses((status = 200, body = Message), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Change the caller's reaction.
pub async fn react<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Json(input): Json<ReactionInput>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .react(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
                input.emoji,
                input.add,
                input.nonce,
            )
            .await?,
    ))
}

#[utoipa::path(operation_id = "entity_message_get_thread", get, path = "/messages/{parent_type}/{parent_id}/threads/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path)), responses((status = 200, body = MessageThread)))]
/// Open a specific discussion from a link or annotation.
pub async fn get_thread<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
) -> Result<Json<MessageThread>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .get_thread(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
            )
            .await?,
    ))
}

/// Transient typing update.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct TypingInput {
    /// Root being replied to, absent for the parent composer.
    pub thread_id: Option<Uuid>,
    /// Whether the caller is typing.
    pub active: bool,
    /// Client mutation nonce.
    pub nonce: Option<String>,
}

#[utoipa::path(operation_id = "entity_message_typing", post, path = "/messages/{parent_type}/{parent_id}/typing", params(("parent_type" = String, Path), ("parent_id" = String, Path)), request_body = TypingInput, responses((status = 204)))]
/// Broadcast typing within an authorized discussion.
pub async fn typing<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Json(input): Json<TypingInput>,
) -> Result<StatusCode, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state
        .service
        .typing(
            receipt(state.access.as_ref(), &user, &path).await?,
            input.thread_id,
            input.active,
            input.nonce,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(operation_id = "entity_message_patch_thread", patch, path = "/messages/{parent_type}/{parent_id}/threads/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path)), request_body = ThreadPatch, responses((status = 200, body = ThreadState), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Update a discussion's lifecycle and placement.
pub async fn patch_thread<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Json(input): Json<ThreadPatch>,
) -> Result<Json<ThreadState>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .patch_thread(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
                input,
            )
            .await?,
    ))
}

#[utoipa::path(operation_id = "entity_message_delete_thread", delete, path = "/messages/{parent_type}/{parent_id}/threads/{id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("id" = Uuid, Path), NonceQuery), responses((status = 200, body = ThreadState), (status = 503, description = "Channel is busy; retry after Retry-After seconds")))]
/// Explicitly remove a discussion.
pub async fn delete_thread<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Query(query): Query<NonceQuery>,
) -> Result<Json<ThreadState>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    Ok(Json(
        state
            .service
            .delete_thread(
                receipt(state.access.as_ref(), &user, &path).await?,
                path_id(&path)?,
                query.nonce,
            )
            .await?,
    ))
}

/// Historical link kind.
#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct LegacyQuery {
    /// Resolve a thread id instead of a comment id.
    #[serde(default)]
    pub thread: bool,
}

#[utoipa::path(operation_id = "entity_message_legacy", get, path = "/messages/{parent_type}/{parent_id}/legacy/{legacy_id}", params(("parent_type" = String, Path), ("parent_id" = String, Path), ("legacy_id" = i64, Path), LegacyQuery), responses((status = 200, body = Message)))]
/// Resolve an old link under current parent permissions.
pub async fn legacy<A, Auth>(
    State(state): State<MessagesRouterState<A, Auth>>,
    user: MacroAuthorizationExtractor<Auth, AnyPrincipal>,
    Path(path): Path<ParentPath>,
    Query(query): Query<LegacyQuery>,
) -> Result<Json<Message>, MessageHttpError>
where
    A: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    let id = path
        .legacy_id
        .ok_or(MessageError::Invalid("legacy id required"))?;
    Ok(Json(
        state
            .service
            .resolve_legacy(
                receipt(state.access.as_ref(), &user, &path).await?,
                id,
                query.thread,
            )
            .await?,
    ))
}

#[cfg(test)]
mod test;
