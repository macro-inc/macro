//! The sender's routes.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use macro_authorization::{MacroAuthorizationExtractor, MacroAuthorizationService, UserOnly};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::error::{ApiError, ErrorResponse};
use super::{ContractsRouterState, DOCUMENT_NAME_HEADER};
use crate::domain::models::{
    ContractDatabase, ConvertedFrom, DocumentId, DocumentSource, Packet, PacketDocument,
    PacketError, PacketField, PacketId, RecipientId,
};
use crate::domain::ports::{ContractsError, DocumentUpload};
use crate::domain::service::{NewPacket, PacketChanges, PacketPage, Workspace};
use crate::domain::views::ListedPacket;

/// What a stored document is served as.
pub(super) const PDF_CONTENT_TYPE: &str = "application/pdf";

/// A PDF's bytes, as the API document describes them.
#[derive(ToSchema)]
#[schema(as = ContractPdfBytes, value_type = String, format = Binary)]
pub struct PdfBytes(
    #[expect(
        dead_code,
        reason = "this type only describes a body in the API document"
    )]
    Vec<u8>,
);

/// The signed-in sender.
type Sender<Authorization> = MacroAuthorizationExtractor<Authorization, UserOnly>;
/// The router's state.
type RouterState<Authorization> = State<ContractsRouterState<Authorization>>;

/// The sender's Macro user id.
fn user_of<Authorization: MacroAuthorizationService>(sender: &Sender<Authorization>) -> String {
    sender.authorization.macro_user_id.to_string()
}

/// A new database.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ContractsNewDatabase)]
pub struct NewDatabase {
    /// Its name.
    pub name: String,
}

/// A draft's fields.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ContractsFieldsBody)]
pub struct FieldsBody {
    /// Every field the draft has from now on.
    pub fields: Vec<PacketField>,
}

/// Why a packet is withdrawn or declined.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ContractsReasonBody)]
pub struct ReasonBody {
    /// The reason, in the writer's words.
    pub reason: String,
}

/// The packet to fold into another.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractsMergeBody)]
pub struct MergeBody {
    /// The packet that is folded in and removed.
    pub source_id: PacketId,
}

/// The document that takes another's place.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContractsReplaceBody)]
pub struct ReplaceBody {
    /// A stored document no packet holds yet.
    pub replacement_id: DocumentId,
}

/// A signing link's secret.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ContractsSigningLink)]
pub struct SigningLink {
    /// What the link ends in. Anyone holding it can sign as the recipient.
    pub token: String,
}

/// Whether a packet's audit log is intact.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ContractsAuditCheck)]
pub struct AuditCheck {
    /// Whether every entry follows from the one before it.
    pub intact: bool,
}

/// Where a page of packets starts.
#[derive(Debug, Deserialize, IntoParams)]
pub struct PageQuery {
    /// The `next` of the page before; left out for the first page.
    pub before: Option<Uuid>,
}

/// Where a poll for changes starts.
#[derive(Debug, Deserialize, IntoParams)]
pub struct ChangesQuery {
    /// The `asOf` of the workspace or of the poll before.
    pub since: chrono::DateTime<chrono::Utc>,
}

/// What an uploaded PDF is.
#[derive(Debug, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
pub struct ImportQuery {
    /// How many pages it has.
    pub page_count: u32,
    /// Where the sender got it; an upload when left out.
    pub source: Option<DocumentSource>,
    /// The format it was converted from, if any.
    pub converted_from: Option<ConvertedFrom>,
}

#[utoipa::path(get, tag = "contracts", operation_id = "get_contracts_workspace", path = "/contracts/workspace",
    responses((status = 200, body = Workspace), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn workspace<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
) -> Result<Json<Workspace>, ApiError> {
    Ok(Json(state.service.workspace(&user_of(&sender)).await?))
}

#[utoipa::path(get, tag = "contracts", operation_id = "list_contract_packets", path = "/contracts/packets",
    params(PageQuery),
    responses((status = 200, body = PacketPage), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn list<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Query(page): Query<PageQuery>,
) -> Result<Json<PacketPage>, ApiError> {
    let before = page.before.map(PacketId);
    Ok(Json(
        state.service.packets(&user_of(&sender), before).await?,
    ))
}

#[utoipa::path(get, tag = "contracts", operation_id = "list_contract_packet_changes", path = "/contracts/packets/changes",
    params(ChangesQuery),
    responses((status = 200, body = PacketChanges), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn changes<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Query(query): Query<ChangesQuery>,
) -> Result<Json<PacketChanges>, ApiError> {
    let changes = state
        .service
        .changes(&user_of(&sender), query.since)
        .await?;
    Ok(Json(changes))
}

#[utoipa::path(post, tag = "contracts", operation_id = "create_contract_packet", path = "/contracts/packets",
    request_body = NewPacket,
    responses((status = 200, body = Packet), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn create<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Json(new): Json<NewPacket>,
) -> Result<Json<Packet>, ApiError> {
    Ok(Json(
        state.service.create_draft(&user_of(&sender), new).await?,
    ))
}

#[utoipa::path(get, tag = "contracts", operation_id = "get_contract_packet", path = "/contracts/packets/{packet}",
    params(("packet" = Uuid, Path, description = "The packet")),
    responses((status = 200, body = ListedPacket), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn read<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<Json<ListedPacket>, ApiError> {
    let listed = state
        .service
        .packet(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(Json(listed))
}

#[utoipa::path(delete, tag = "contracts", operation_id = "delete_contract_draft", path = "/contracts/packets/{packet}",
    params(("packet" = Uuid, Path, description = "A packet that was never sent")),
    responses((status = 204), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn delete_draft<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .delete_draft(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put, tag = "contracts", operation_id = "save_contract_packet_fields", path = "/contracts/packets/{packet}/fields",
    params(("packet" = Uuid, Path, description = "A draft")),
    request_body = FieldsBody,
    responses((status = 200, body = Packet), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn save_fields<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
    Json(body): Json<FieldsBody>,
) -> Result<Json<Packet>, ApiError> {
    let saved = state
        .service
        .save_fields(&user_of(&sender), PacketId(packet), body.fields)
        .await?;
    Ok(Json(saved))
}

#[utoipa::path(post, tag = "contracts", operation_id = "send_contract_packet", path = "/contracts/packets/{packet}/send",
    params(("packet" = Uuid, Path, description = "A draft")),
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn send<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<Json<Packet>, ApiError> {
    let sent = state
        .service
        .send(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(Json(sent))
}

#[utoipa::path(post, tag = "contracts", operation_id = "remind_contract_packet_signers", path = "/contracts/packets/{packet}/remind",
    params(("packet" = Uuid, Path, description = "A packet out for signature")),
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn remind<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<Json<Packet>, ApiError> {
    let reminded = state
        .service
        .remind(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(Json(reminded))
}

#[utoipa::path(post, tag = "contracts", operation_id = "void_contract_packet", path = "/contracts/packets/{packet}/void",
    params(("packet" = Uuid, Path, description = "A packet out for signature")),
    request_body = ReasonBody,
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn void<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<Packet>, ApiError> {
    let voided = state
        .service
        .void(&user_of(&sender), PacketId(packet), body.reason)
        .await?;
    Ok(Json(voided))
}

#[utoipa::path(post, tag = "contracts", operation_id = "mark_contract_packet_signed_offline", path = "/contracts/packets/{packet}/signed-offline",
    params(("packet" = Uuid, Path, description = "A packet that was sent")),
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn mark_signed_offline<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<Json<Packet>, ApiError> {
    let marked = state
        .service
        .mark_signed_offline(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(Json(marked))
}

#[utoipa::path(post, tag = "contracts", operation_id = "merge_contract_packets", path = "/contracts/packets/{packet}/merge",
    params(("packet" = Uuid, Path, description = "The packet that is kept")),
    request_body = MergeBody,
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn merge<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
    Json(body): Json<MergeBody>,
) -> Result<Json<Packet>, ApiError> {
    let merged = state
        .service
        .merge(&user_of(&sender), PacketId(packet), body.source_id)
        .await?;
    Ok(Json(merged))
}

#[utoipa::path(post, tag = "contracts", operation_id = "replace_contract_packet_document", path = "/contracts/packets/{packet}/documents/{document}/replace",
    params(("packet" = Uuid, Path, description = "A packet out for signature"), ("document" = Uuid, Path, description = "The document to replace")),
    request_body = ReplaceBody,
    responses((status = 200, body = Packet), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse), (status = 429, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn replace_document<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path((packet, document)): Path<(Uuid, Uuid)>,
    Json(body): Json<ReplaceBody>,
) -> Result<Json<Packet>, ApiError> {
    let replaced = state
        .service
        .replace_document(
            &user_of(&sender),
            PacketId(packet),
            DocumentId(document),
            body.replacement_id,
        )
        .await?;
    Ok(Json(replaced))
}

#[utoipa::path(post, tag = "contracts", operation_id = "create_contract_signing_link", path = "/contracts/packets/{packet}/recipients/{recipient}/signing-link",
    params(("packet" = Uuid, Path, description = "A packet out for signature"), ("recipient" = Uuid, Path, description = "A signer whose turn it is")),
    responses((status = 200, body = SigningLink), (status = 404, body = ErrorResponse), (status = 409, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn signing_link<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path((packet, recipient)): Path<(Uuid, Uuid)>,
) -> Result<Json<SigningLink>, ApiError> {
    let secret = state
        .service
        .signing_link(&user_of(&sender), PacketId(packet), RecipientId(recipient))
        .await?;
    Ok(Json(SigningLink {
        token: secret.expose().to_owned(),
    }))
}

#[utoipa::path(get, tag = "contracts", operation_id = "check_contract_packet_audit_log", path = "/contracts/packets/{packet}/audit-check",
    params(("packet" = Uuid, Path, description = "The packet")),
    responses((status = 200, body = AuditCheck), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn audit_check<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(packet): Path<Uuid>,
) -> Result<Json<AuditCheck>, ApiError> {
    let intact = state
        .service
        .verify_log(&user_of(&sender), PacketId(packet))
        .await?;
    Ok(Json(AuditCheck { intact }))
}

#[utoipa::path(post, tag = "contracts", operation_id = "create_contract_database", path = "/contracts/databases",
    request_body = NewDatabase,
    responses((status = 200, body = ContractDatabase), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn create_database<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Json(new): Json<NewDatabase>,
) -> Result<Json<ContractDatabase>, ApiError> {
    let database = state
        .service
        .create_database(&user_of(&sender), &new.name)
        .await?;
    Ok(Json(database))
}

#[utoipa::path(post, tag = "contracts", operation_id = "import_contract_document", path = "/contracts/documents",
    params(ImportQuery, ("x-macro-document-name" = String, Header, description = "The document's name without an extension, percent-encoded UTF-8")),
    request_body(content = PdfBytes, content_type = "application/pdf", description = "The PDF, at most 25 MiB"),
    responses((status = 200, body = PacketDocument), (status = 400, body = ErrorResponse), (status = 404, body = ErrorResponse), (status = 413, body = ErrorResponse), (status = 415, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn import_document<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Query(query): Query<ImportQuery>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Json<PacketDocument>, ApiError> {
    let name = headers
        .get(DOCUMENT_NAME_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| urlencoding::decode(value).ok())
        .ok_or(ContractsError::Packet(PacketError::Invalid(
            "a document needs a name",
        )))?;
    let upload = DocumentUpload {
        name: name.into_owned(),
        bytes,
        page_count: query.page_count,
        source: query.source.unwrap_or(DocumentSource::Upload),
        converted_from: query.converted_from,
    };
    let document = state
        .service
        .import_document(&user_of(&sender), upload)
        .await?;
    Ok(Json(document))
}

#[utoipa::path(get, tag = "contracts", operation_id = "get_contract_document", path = "/contracts/documents/{document}",
    params(("document" = Uuid, Path, description = "One of the sender's stored documents")),
    responses((status = 200, body = PdfBytes, content_type = "application/pdf"), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn read_document<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(document): Path<Uuid>,
) -> Result<Response, ApiError> {
    let bytes = state
        .service
        .document(&user_of(&sender), DocumentId(document))
        .await?;
    Ok(([(CONTENT_TYPE, PDF_CONTENT_TYPE)], bytes).into_response())
}

#[utoipa::path(delete, tag = "contracts", operation_id = "discard_contract_document", path = "/contracts/documents/{document}",
    params(("document" = Uuid, Path, description = "A stored document no packet holds")),
    responses((status = 204), (status = 404, body = ErrorResponse)))]
#[tracing::instrument(skip_all, err(Debug))]
pub(super) async fn discard_document<Authorization: MacroAuthorizationService>(
    State(state): RouterState<Authorization>,
    sender: Sender<Authorization>,
    Path(document): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state
        .service
        .discard_document(&user_of(&sender), DocumentId(document))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
