//! Public open-tracking pixel and the authorized per-thread read path.
use super::context::{ApiContext, AuthorizationService, EmailEntityAccessService};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use email_core::read_receipts::{
    ReadReceiptCursor, ReadReceiptEventPage, ReadReceiptRequest, RecentReadReceiptPage,
};
use macro_authorization_inbound::{MacroAuthorizationExtractor, UserOrInternal};
use uuid::Uuid;
use {email_core::read_receipts::MessageReadReceipt, email_core::read_receipts::ReadReceiptError};
use {
    entity_access_core::{
        models::{EntityType, ViewAccessLevel},
        ports::EntityAccessService,
    },
    entity_access_inbound::axum_extractors::{ExtractorError, ThreadAccessLevelExtractor},
};

/// A 1×1 transparent GIF.
const PIXEL_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

/// Every request gets the same uncacheable pixel so the response reveals nothing
/// about the token, and each open reaches the server.
#[utoipa::path(get, path = "/opens/{token}", tag = "email",
    operation_id = "get_read_receipt_pixel",
    params(("token" = String, Path, description = "Opaque pixel token")),
    responses((status = 200, content_type = "image/gif", description = "Transparent pixel, for any token")))]
pub(crate) async fn pixel(
    State(state): State<ApiContext>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let request = ReadReceiptRequest::from_user_agent(
        headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok()),
    );
    let _ = state.read_receipts.record_open(&token, request).await;
    (
        [
            (header::CONTENT_TYPE, "image/gif"),
            (
                header::CACHE_CONTROL,
                "no-store, no-cache, must-revalidate, private, max-age=0",
            ),
            (header::PRAGMA, "no-cache"),
            (header::EXPIRES, "0"),
        ],
        PIXEL_GIF,
    )
}

/// Keyset pagination and optional selected inboxes.
#[derive(serde::Deserialize, utoipa::IntoParams)]
pub(crate) struct ReceiptQuery {
    before_at: Option<chrono::DateTime<chrono::Utc>>,
    before_id: Option<Uuid>,
    /// Comma-separated inbox ids. Omission means all accessible inboxes.
    inbox_ids: Option<String>,
}

impl ReceiptQuery {
    fn cursor(&self) -> Result<Option<ReadReceiptCursor>, StatusCode> {
        match (self.before_at, self.before_id) {
            (Some(observed_at), Some(id)) => Ok(Some(ReadReceiptCursor { observed_at, id })),
            (None, None) => Ok(None),
            _ => Err(StatusCode::BAD_REQUEST),
        }
    }
}

fn receipt_error(error: ReadReceiptError) -> StatusCode {
    match error {
        ReadReceiptError::Unauthorized => StatusCode::UNAUTHORIZED,
        ReadReceiptError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[utoipa::path(post, path = "/email/threads/{thread_id}/read-receipts/{message_id}/open", tag = "email",
    operation_id = "record_message_read_receipt",
    params(("thread_id" = Uuid, Path), ("message_id" = Uuid, Path)),
    responses((status = 204), (status = 401), (status = 403)))]
pub(crate) async fn record_authenticated(
    State(state): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    access: ThreadAccessLevelExtractor<
        ViewAccessLevel,
        EmailEntityAccessService,
        AuthorizationService,
    >,
    Path((_thread_id, message_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    if !authorization.authorization.user.is_human_session() {
        return Err(StatusCode::FORBIDDEN);
    }
    let request = ReadReceiptRequest::from_user_agent(
        headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok()),
    );
    state
        .read_receipts
        .record_authenticated(access.entity_access_receipt, message_id, request)
        .await
        .map_err(receipt_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/email/threads/{thread_id}/read-receipts/{message_id}", tag = "email",
    operation_id = "get_message_read_receipt_events",
    params(("thread_id" = Uuid, Path), ("message_id" = Uuid, Path), ReceiptQuery),
    responses((status = 200, body = ReadReceiptEventPage), (status = 400), (status = 401), (status = 403)))]
pub(crate) async fn message_events(
    State(state): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path((thread_id, message_id)): Path<(Uuid, Uuid)>,
    Query(params): Query<ReceiptQuery>,
) -> Result<Json<ReadReceiptEventPage>, StatusCode> {
    let cursor = params.cursor()?;
    let access = state
        .entity_access_service
        .generate_relationship_access_receipt::<ViewAccessLevel>(
            &authorization.authorization.user.macro_user_id,
            &thread_id,
            EntityType::EmailThread,
        )
        .await
        .map_err(|error| ExtractorError::from(error).into_response().status())?;
    state
        .read_receipts
        .message_events(access, message_id, cursor.as_ref())
        .await
        .map(Json)
        .map_err(receipt_error)
}

#[utoipa::path(get, path = "/email/read-receipts", tag = "email",
    operation_id = "get_recent_read_receipts", params(ReceiptQuery),
    responses((status = 200, body = RecentReadReceiptPage), (status = 400), (status = 401)))]
pub(crate) async fn recent_events(
    State(state): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Query(params): Query<ReceiptQuery>,
) -> Result<Json<RecentReadReceiptPage>, StatusCode> {
    let cursor = params.cursor()?;
    let inboxes = params
        .inbox_ids
        .map(|ids| {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            if ids.split(',').count() > 100 {
                return Err(StatusCode::BAD_REQUEST);
            }
            ids.split(',')
                .map(|id| Uuid::parse_str(id).map_err(|_| StatusCode::BAD_REQUEST))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    state
        .read_receipts
        .recent_events(
            &authorization.authorization.user.macro_user_id,
            inboxes.as_deref(),
            cursor.as_ref(),
        )
        .await
        .map(Json)
        .map_err(receipt_error)
}

/// Open state of the caller's tracked, sent messages in one thread.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct ThreadReadReceipts {
    receipts: Vec<MessageReadReceipt>,
}

#[utoipa::path(get, path = "/email/threads/{thread_id}/read-receipts", tag = "email",
    operation_id = "get_thread_read_receipts",
    params(("thread_id" = uuid::Uuid, Path, description = "Authorized email thread")),
    responses((status = 200, body = ThreadReadReceipts), (status = 401), (status = 403)))]
pub(crate) async fn thread(
    State(state): State<ApiContext>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Path(thread_id): Path<Uuid>,
) -> Result<Json<ThreadReadReceipts>, StatusCode> {
    let access = state
        .entity_access_service
        .generate_relationship_access_receipt::<ViewAccessLevel>(
            &authorization.authorization.user.macro_user_id,
            &thread_id,
            EntityType::EmailThread,
        )
        .await
        .map_err(|error| ExtractorError::from(error).into_response().status())?;
    state
        .read_receipts
        .thread_receipts(access)
        .await
        .map(|receipts| Json(ThreadReadReceipts { receipts }))
        .map_err(|error| match error {
            ReadReceiptError::Unauthorized => StatusCode::UNAUTHORIZED,
            ReadReceiptError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        })
}
