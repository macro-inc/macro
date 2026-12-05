pub mod chat_history;
pub mod chat_history_batch_messages;

use super::context::{ApiContext, DcsAuthorizationService};
use ai_chat_core::service::ChatServiceImpl;
use ai_chat_outbound::postgres::PgChatRepo;
use axum::{
    Router,
    extract::Request,
    middleware::Next,
    response::Response,
    routing::{get, post},
};
use bots_outbound::pg_bots_repo::PgBotsRepo;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use tower::ServiceBuilder;
use {
    ai_chat_inbound::http::router::ChatRouterState,
    ai_chat_inbound::http::router::chat_create_router,
    ai_chat_inbound::http::router::chat_id_router, ai_chat_inbound::http::router::chat_view_router,
};
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

/// Requires an authenticated acting user before the request proceeds.
///
/// Applied to the owner/editor-only `/{chat_id}` routes (delete, patch,
/// tool calls, etc.) so missing/invalid credentials get a 401 before
/// `ensure_chat_exists` performs its lookup (and 404s), rather than falling
/// through to the entity-access-level authorization check. It is
/// deliberately **not** applied to the read-only `GET /{chat_id}` route
/// (built via `chat_view_router`): chats can have public-view link sharing
/// enabled, and that route's own `ChatAccessLevelExtractor` already grants
/// anonymous callers `ViewAccessLevel` access in that case.
async fn require_authenticated_user(
    _user: MacroAuthorizationExtractor<DcsAuthorizationService, UserOrInternal>,
    req: Request,
    next: Next,
) -> Response {
    next.run(req).await
}

pub fn router(state: ApiContext) -> Router<ApiContext> {
    let access_repo = PgAccessRepository::new(state.db.clone());
    let access_service = EntityAccessServiceImpl::new(access_repo);
    let chat_repo = PgChatRepo::new(
        state.db.clone(),
        OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(state.db.clone()))),
    );

    let chat_service = ChatServiceImpl::new(
        chat_repo,
        state.all_tools.clone(),
        state.tool_service_context.clone(),
        entity_access_management_core::service::EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(state.db.clone()),
        ),
    )
    .with_event_broker(state.macro_event_broker.clone());
    let chat_state = ChatRouterState::new(
        chat_service,
        access_service,
        state.authorization_state.clone(),
        state.user_permissions_service.clone(),
        state.non_user_owners,
    );

    let ensure_chat_exists = axum::middleware::from_fn_with_state(
        state.clone(),
        macro_middleware::cloud_storage::chat::ensure_chat_exists::handler,
    );
    let require_user =
        axum::middleware::from_fn_with_state(state.clone(), require_authenticated_user);

    Router::new()
        // Create route — no ensure_chat_exists; the handler's authorization
        // extractor enforces authentication.
        // Note: free users are intentionally no longer capped by chat/document count,
        // so no quota-enforcement middleware is applied here.
        .merge(chat_create_router(chat_state.clone()))
        // Read-only view route — ensure_chat_exists only. No auth gate:
        // ChatAccessLevelExtractor<ViewAccessLevel, ..> permits anonymous
        // callers when the chat has public-view link sharing enabled.
        .merge(chat_view_router(chat_state.clone()).layer(ensure_chat_exists.clone()))
        // Remaining /{chat_id} routes — require an authenticated user, then
        // ensure_chat_exists for ChatAccessLevelExtractor
        .merge(
            chat_id_router(chat_state).layer(
                ServiceBuilder::new()
                    .layer(require_user.clone())
                    .layer(ensure_chat_exists.clone()),
            ),
        )
        // History routes — remain in DCS
        .route(
            "/history/{chat_id}",
            get(chat_history::get_chat_history_handler).layer(
                ServiceBuilder::new()
                    .layer(require_user)
                    .layer(ensure_chat_exists),
            ),
        )
        .route(
            "/history_batch_messages",
            post(chat_history_batch_messages::get_chat_history_batch_messages_handler),
        )
}
