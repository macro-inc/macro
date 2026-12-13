//! Thin Axum inbound adapter for the unified Office document runtime
//! (`.docx`, `.pptx`, `.xlsx`, `.xlsm`).
//!
//! Mounted under `/documents` in `document_storage_service`, exposing:
//! - `POST /documents/{document_id}/office/open` — idempotent lazy v0 upgrade
//! - `GET /documents/{document_id}/office/projection` — live structured projection
//! - `POST /documents/{document_id}/office/edits` — CAS-retried CRDT edit
//! - `GET /documents/{document_id}/office/assets/{blob_id}` — authenticated, XSS-hardened asset read
//! - `POST /documents/{document_id}/office/assets` — authenticated document-scoped asset upload
//!
//! Authorization decisions happen exclusively through `DocumentAccessExtractor`
//! (`EntityAccessReceipt<ViewAccessLevel | EditAccessLevel>`) and `office_runtime_core`.

#![deny(missing_docs)]

pub mod axum_router;
pub mod error;
pub mod media_policy;

pub use axum_router::{
    ApplyOfficeEditRequest, ApplyOfficeEditResponse, DocumentServiceLookup,
    OfficeDocumentFormatDto, OfficeDocumentLookup, OfficeEditMediaUpload, OfficeOpenOutcomeDto,
    OfficeProjectionResponse, OfficeRuntimeApiDoc, OfficeRuntimeRouterState,
    OpenOfficeDocumentResponse, UploadOfficeAssetResponse, office_runtime_router,
};
pub use error::OfficeRuntimeRejection;
pub use media_policy::{
    ASSET_CACHE_CONTROL, ASSET_CONTENT_SECURITY_POLICY, ASSET_NOSNIFF, AssetResponsePolicy,
    resolve_asset_response_policy,
};
