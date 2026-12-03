//! Thin HTTP mapping. The sender's routes authenticate a Macro user; the
//! signing routes take a signing link's secret and no account. Who may do
//! what is decided in `ContractsService`.

pub mod error;
mod packets;
mod signing;

use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, FromRef};
use axum::http::HeaderValue;
use axum::http::header::CACHE_CONTROL;
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::{get, post, put};
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use rate_limit::RateLimitService;
use utoipa::OpenApi;

use crate::domain::service::{ContractsService, MAX_DOCUMENT_BYTES};

/// The header a signing link's secret travels in, so it stays out of URLs,
/// and so out of access logs and traces.
pub const SIGNING_LINK_HEADER: &str = "x-macro-signing-link";
/// The header an uploaded document's name travels in, percent-encoded, so a
/// document's name stays out of URLs like the rest of a packet's content.
pub const DOCUMENT_NAME_HEADER: &str = "x-macro-document-name";
/// Largest JSON body a route accepts: a signer's two signature images and
/// their field values.
const MAX_JSON_BYTES: usize = 1024 * 1024;
/// Room for the multipart-free upload's own framing beside the PDF.
const UPLOAD_SLACK_BYTES: usize = 64 * 1024;

/// What the sender's routes need.
pub struct ContractsRouterState<Authorization> {
    /// The packet use cases.
    pub service: Arc<ContractsService>,
    /// The shared Macro credential check.
    pub authorization: MacroAuthorizationState<Authorization>,
}

impl<Authorization> Clone for ContractsRouterState<Authorization> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Authorization> FromRef<ContractsRouterState<Authorization>>
    for MacroAuthorizationState<Authorization>
{
    fn from_ref(state: &ContractsRouterState<Authorization>) -> Self {
        state.authorization.clone()
    }
}

/// The routes a signed-in sender uses, to be nested at `/contracts`.
pub fn router<Authorization, RouterState>(
    state: ContractsRouterState<Authorization>,
) -> Router<RouterState>
where
    Authorization: MacroAuthorizationService,
    RouterState: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/documents",
            post(packets::import_document::<Authorization>).layer(DefaultBodyLimit::max(
                MAX_DOCUMENT_BYTES + UPLOAD_SLACK_BYTES,
            )),
        )
        .route(
            "/documents/{document}",
            get(packets::read_document::<Authorization>)
                .delete(packets::discard_document::<Authorization>),
        )
        .route("/workspace", get(packets::workspace::<Authorization>))
        .route(
            "/databases",
            post(packets::create_database::<Authorization>),
        )
        .route(
            "/packets",
            get(packets::list::<Authorization>).post(packets::create::<Authorization>),
        )
        .route("/packets/changes", get(packets::changes::<Authorization>))
        .route(
            "/packets/{packet}",
            get(packets::read::<Authorization>).delete(packets::delete_draft::<Authorization>),
        )
        .route(
            "/packets/{packet}/fields",
            put(packets::save_fields::<Authorization>),
        )
        .route(
            "/packets/{packet}/send",
            post(packets::send::<Authorization>),
        )
        .route(
            "/packets/{packet}/remind",
            post(packets::remind::<Authorization>),
        )
        .route(
            "/packets/{packet}/void",
            post(packets::void::<Authorization>),
        )
        .route(
            "/packets/{packet}/signed-offline",
            post(packets::mark_signed_offline::<Authorization>),
        )
        .route(
            "/packets/{packet}/merge",
            post(packets::merge::<Authorization>),
        )
        .route(
            "/packets/{packet}/documents/{document}/replace",
            post(packets::replace_document::<Authorization>),
        )
        .route(
            "/packets/{packet}/recipients/{recipient}/signing-link",
            post(packets::signing_link::<Authorization>),
        )
        .route(
            "/packets/{packet}/audit-check",
            get(packets::audit_check::<Authorization>),
        )
        .layer(DefaultBodyLimit::max(MAX_JSON_BYTES))
        .layer(map_response(no_store))
        .with_state(state)
}

/// The routes the holder of a signing link uses, to be nested at
/// `/contracts/signing` outside account authentication.
pub fn signing_router<Limiter, RouterState>(
    service: Arc<ContractsService>,
    limiter: Limiter,
) -> Router<RouterState>
where
    Limiter: RateLimitService + Clone + Send + Sync + 'static,
    RouterState: Send + Sync + 'static,
{
    Router::new()
        .route("/session", get(signing::session))
        .route("/documents/{document}", get(signing::read_document))
        .route("/view", post(signing::record_view))
        .route("/disclosure", post(signing::accept_disclosure))
        .route("/sign", post(signing::sign))
        .route("/decline", post(signing::decline))
        .layer(DefaultBodyLimit::max(MAX_JSON_BYTES))
        .layer(axum::middleware::from_fn_with_state(
            limiter,
            signing::limit::<Limiter>,
        ))
        .layer(map_response(no_store))
        .with_state(service)
}

/// Keep packets and signed documents out of every cache.
async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The Contracts part of the service's OpenAPI document.
#[derive(OpenApi)]
#[openapi(
    paths(
        packets::workspace,
        packets::list,
        packets::changes,
        packets::create,
        packets::read,
        packets::delete_draft,
        packets::save_fields,
        packets::send,
        packets::remind,
        packets::void,
        packets::mark_signed_offline,
        packets::merge,
        packets::replace_document,
        packets::signing_link,
        packets::audit_check,
        packets::create_database,
        packets::import_document,
        packets::read_document,
        packets::discard_document,
        signing::session,
        signing::read_document,
        signing::record_view,
        signing::accept_disclosure,
        signing::sign,
        signing::decline,
    ),
    components(schemas(
        crate::domain::models::Packet,
        crate::domain::models::PacketDocument,
        crate::domain::models::ContractDatabase,
        crate::domain::models::SigningInput,
        crate::domain::service::NewPacket,
        crate::domain::service::PacketPage,
        crate::domain::service::PacketChanges,
        crate::domain::service::Workspace,
        crate::domain::views::ListedPacket,
        crate::domain::views::SigningSession,
        error::ErrorCode,
        error::ErrorResponse,
        packets::NewDatabase,
        packets::FieldsBody,
        packets::ReasonBody,
        packets::MergeBody,
        packets::ReplaceBody,
        packets::SigningLink,
        packets::AuditCheck,
        packets::PdfBytes,
    )),
    tags((name = "contracts", description = "Signing packets and their signing links"))
)]
pub struct ContractsApi;

#[cfg(test)]
mod test;
