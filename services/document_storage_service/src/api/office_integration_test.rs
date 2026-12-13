//! Real-Postgres (`macro_db_migrator`) + local fake-Sync + local fake-S3 end-to-end
//! integration tests for Wave 3A Office runtime wiring:
//! - Lazy v0 `.xlsx`/`.xlsm`/`.pptx`/`.docx` upgrade (`contentLocation='sync_service'`, v0 untouched)
//! - Live projection & 3x CAS edit retry with minted `DocumentPermissionToken`
//! - Private document-scoped asset upload & authenticated download (SHA-256 verified, XSS headers,
//!   SVG/HTML forced to `application/octet-stream` + `attachment`, cross-doc IDOR 404, authz 401)
//! - Full-parity export + version-keyed S3 cache hit
//! - `copy_document` preserves sync room & isolates copied `office-assets/`
//! - `delete_document` deletes `office-assets/{doc_id}/*` without touching other documents

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG,
    HeaderName, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete as axum_delete, get, head, post};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64_STANDARD};
use bots_outbound::pg_bots_repo::PgBotsRepo;
use documents_core::content::{DocumentContent, DocumentContentLocation};
use documents_core::ports::{DocumentRepo, PresignedUploadUrlPort};
use documents_outbound::pg_document_repo::PgDocumentRepo;
use documents_outbound::s3_upload_url::S3UploadUrlAdapter;
use entity_access_core::models::{
    Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType, ViewAccessLevel,
};
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use http_body_util::BodyExt;
use loro::{ExportMode, LoroDoc};
use macro_authorization_core::models::{
    AuthorizedUserApiKey, BotActingUserClaims, BotAuthentication, BotScope, InternalIdentityClaims,
    MacroAuthorizationError, ValidatedCredential,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use model_user::UserContext;
use office_assets_core::OfficeAssetOrchestrator;
use office_assets_outbound::{DocumentS3AssetBlobStore, office_asset_prefix};
use office_conformance::{check_package_invariants, diff_packages};
use office_runtime_core::{OfficeDocumentRuntime, OfficeFormat, SyncedOfficeExport};
use office_runtime_inbound::{
    ASSET_CACHE_CONTROL, ASSET_CONTENT_SECURITY_POLICY, ASSET_NOSNIFF, ApplyOfficeEditResponse,
    OfficeDocumentFormatDto, OfficeDocumentLookup, OfficeOpenOutcomeDto, OfficeRuntimeRouterState,
    OpenOfficeDocumentResponse, UploadOfficeAssetResponse, office_runtime_router,
};
use office_runtime_outbound::{
    DocumentsCoreOfficeRepo, S3LegacyOfficeArchive, SyncServiceOfficeRoom,
    TokioBlockingComputeExecutor,
};
use opc_core::{ContentType, OpcPackage, PartPath, RelSource, RelType, Relationships, Sha256Hex};
use permissions_types::share_permission::access_level::AccessLevel;
use rootcause::Report;
use s3_key::build_cloud_storage_bucket_document_key;
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared_types::document::DocumentBasic;
use sheets_core::{WORKBOOK_CONTENT_TYPE, WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE};
use slides_core::{PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE};
use sqlx::PgPool;
use sync_service_client::SyncServiceClient;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tower::ServiceExt;
use uuid::Uuid;
use word_core::{DOCUMENT_CONTENT_TYPE, IMAGE_REL_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE};

use crate::api::documents::export_document::office_export_cache_key;

const OWNER_ID: &str = "macro|office-owner@example.com";
const VIEWER_ID: &str = "macro|office-viewer@example.com";
const OUTSIDER_ID: &str = "macro|office-outsider@example.com";
const OWNER_JWT: &str = "jwt-office-owner";
const VIEWER_JWT: &str = "jwt-office-viewer";
const OUTSIDER_JWT: &str = "jwt-office-outsider";
const INTERNAL_KEY: &str = "test-sync-internal-key";
const JWT_SECRET: &str = "test-office-integration-jwt-secret";
const TEST_BUCKET: &str = "test-doc-storage-bucket";
const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

#[derive(Clone, Default)]
struct TestAuthService;

impl MacroAuthorizationService for TestAuthService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        let user_id = match jwt {
            OWNER_JWT => OWNER_ID,
            VIEWER_JWT => VIEWER_ID,
            OUTSIDER_JWT => OUTSIDER_ID,
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(UserContext {
            user_id: user_id.to_owned(),
            fusion_user_id: format!("fusion-{user_id}"),
            permissions: None,
            organization_id: Some(1),
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_user_api_key(
        &self,
        _api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_bot(
        &self,
        _bot_token: &str,
        _bot_scope: BotScope,
        _acting_user: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

#[derive(Clone)]
struct PgDocLookup(PgDocumentRepo<PgBotsRepo>);

impl OfficeDocumentLookup for PgDocLookup {
    async fn get_basic_document(
        &self,
        document_id: &str,
    ) -> Result<Option<DocumentBasic>, documents_core::models::DocumentError> {
        match self.0.get_basic_document(document_id).await {
            Ok(doc) => Ok(Some(doc)),
            Err(sqlx::Error::RowNotFound) => Ok(None),
            Err(err) => Err(documents_core::models::DocumentError::Internal(err.into())),
        }
    }
}

// --- Local Fake S3 Server ---

#[derive(Default)]
struct FakeS3State {
    objects: Mutex<BTreeMap<String, (String, Vec<u8>)>>,
}

struct FakeS3Server {
    addr: SocketAddr,
    state: Arc<FakeS3State>,
    handle: JoinHandle<()>,
}

impl FakeS3Server {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind s3");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(FakeS3State::default());

        let router = Router::new()
            .route("/{bucket}", get(s3_list).post(s3_bulk_delete))
            .route("/{bucket}/", get(s3_list).post(s3_bulk_delete))
            .route(
                "/{bucket}/{*key}",
                get(s3_get)
                    .put(s3_put_or_copy)
                    .head(s3_head)
                    .delete(s3_delete_one),
            )
            .with_state(Arc::clone(&state));

        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        Self {
            addr,
            state,
            handle,
        }
    }

    fn client(&self) -> aws_sdk_s3::Client {
        let config = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new(
                "test-key",
                "test-secret",
                None,
                None,
                "office-integration-test",
            ))
            .endpoint_url(format!("http://{}", self.addr))
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .build();
        aws_sdk_s3::Client::from_conf(config)
    }

    fn put_raw(&self, key: &str, content_type: &str, bytes: Vec<u8>) {
        self.state
            .objects
            .lock()
            .expect("lock")
            .insert(key.to_owned(), (content_type.to_owned(), bytes));
    }

    fn get_raw(&self, key: &str) -> Option<Vec<u8>> {
        self.state
            .objects
            .lock()
            .expect("lock")
            .get(key)
            .map(|(_, bytes)| bytes.clone())
    }

    fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        self.state
            .objects
            .lock()
            .expect("lock")
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect()
    }
}

impl Drop for FakeS3Server {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn s3_delete_one(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
) -> StatusCode {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND;
    }
    state.objects.lock().expect("lock").remove(&key);
    StatusCode::NO_CONTENT
}

async fn s3_head(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
) -> StatusCode {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND;
    }
    if state.objects.lock().expect("lock").contains_key(&key) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn s3_get(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    let entry = state.objects.lock().expect("lock").get(&key).cloned();
    let Some((ct, bytes)) = entry else {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>NoSuchKey</Code></Error>"#;
        return (
            StatusCode::NOT_FOUND,
            [(CONTENT_TYPE, HeaderValue::from_static("application/xml"))],
            xml,
        )
            .into_response();
    };
    let mut headers = HeaderMap::new();
    if let Ok(val) = HeaderValue::from_str(&ct) {
        headers.insert(CONTENT_TYPE, val);
    }
    (StatusCode::OK, headers, bytes).into_response()
}

async fn s3_put_or_copy(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(copy_source) = headers
        .get("x-amz-copy-source")
        .and_then(|v| v.to_str().ok())
    {
        let decoded = urlencoding::decode(copy_source)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| copy_source.to_owned());
        let prefix = format!("{TEST_BUCKET}/");
        let Some(src_key) = decoded.trim_start_matches('/').strip_prefix(&prefix) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let mut objects = state.objects.lock().expect("lock");
        let Some(entry) = objects.get(src_key).cloned() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        objects.insert(key, entry);
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><CopyObjectResult><ETag>"copied"</ETag></CopyObjectResult>"#;
        return (
            StatusCode::OK,
            [(CONTENT_TYPE, HeaderValue::from_static("application/xml"))],
            xml,
        )
            .into_response();
    }

    let ct = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();
    state
        .objects
        .lock()
        .expect("lock")
        .insert(key, (ct, body.to_vec()));
    (StatusCode::OK, [(ETAG, HeaderValue::from_static("\"ok\""))]).into_response()
}

async fn s3_list(
    State(state): State<Arc<FakeS3State>>,
    Path(bucket): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    let prefix = params.get("prefix").map(String::as_str).unwrap_or("");
    let matching: Vec<(String, usize)> = state
        .objects
        .lock()
        .expect("lock")
        .iter()
        .filter(|(k, _)| k.starts_with(prefix))
        .map(|(k, (_, b))| (k.clone(), b.len()))
        .collect();

    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#,
    );
    xml.push_str(&format!("<Name>{TEST_BUCKET}</Name>"));
    xml.push_str(&format!("<Prefix>{prefix}</Prefix>"));
    xml.push_str("<IsTruncated>false</IsTruncated>");
    for (k, len) in matching {
        xml.push_str(&format!(
            "<Contents><Key>{k}</Key><Size>{len}</Size></Contents>"
        ));
    }
    xml.push_str("</ListBucketResult>");
    (
        StatusCode::OK,
        [(CONTENT_TYPE, HeaderValue::from_static("application/xml"))],
        xml,
    )
        .into_response()
}

async fn s3_bulk_delete(
    State(state): State<Arc<FakeS3State>>,
    Path(bucket): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    let body_str = String::from_utf8_lossy(&body);
    let mut rest = body_str.as_ref();
    let mut keys = Vec::new();
    while let Some(start) = rest.find("<Key>") {
        rest = &rest[start + 5..];
        if let Some(end) = rest.find("</Key>") {
            keys.push(rest[..end].to_owned());
            rest = &rest[end + 6..];
        } else {
            break;
        }
    }
    let mut objects = state.objects.lock().expect("lock");
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><DeleteResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#,
    );
    for key in keys {
        objects.remove(&key);
        xml.push_str(&format!("<Deleted><Key>{key}</Key></Deleted>"));
    }
    xml.push_str("</DeleteResult>");
    (
        StatusCode::OK,
        [(CONTENT_TYPE, HeaderValue::from_static("application/xml"))],
        xml,
    )
        .into_response()
}

// --- Local Fake Sync Service ---

struct SyncEntry {
    doc: LoroDoc,
    version_seq: usize,
}

#[derive(Default)]
struct FakeSyncState {
    rooms: Mutex<HashMap<String, SyncEntry>>,
    forced_conflicts: AtomicUsize,
    snapshot_calls: AtomicUsize,
}

struct FakeSyncServer {
    addr: SocketAddr,
    state: Arc<FakeSyncState>,
    handle: JoinHandle<()>,
}

impl FakeSyncServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind sync");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(FakeSyncState::default());

        let router = Router::new()
            .route("/document/{id}/exists", head(sync_exists))
            .route("/document/{id}/metadata", get(sync_metadata))
            .route("/document/{id}/initialize", post(sync_initialize))
            .route("/document/{id}/snapshot", post(sync_snapshot))
            .route("/document/{id}/state", get(sync_state))
            .route("/document/{id}/update", post(sync_update))
            .route("/document/{id}/copy", post(sync_copy))
            .route("/document/{id}", axum_delete(sync_delete))
            .with_state(Arc::clone(&state));

        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        Self {
            addr,
            state,
            handle,
        }
    }

    fn client(&self) -> SyncServiceClient {
        SyncServiceClient::new_without_redirects(
            INTERNAL_KEY.to_owned(),
            format!("http://{}", self.addr),
        )
    }

    fn force_conflicts(&self, count: usize) {
        self.state.forced_conflicts.store(count, Ordering::SeqCst);
    }

    fn snapshot_calls(&self) -> usize {
        self.state.snapshot_calls.load(Ordering::SeqCst)
    }

    fn has_room(&self, doc_id: &str) -> bool {
        self.state.rooms.lock().expect("lock").contains_key(doc_id)
    }
}

impl Drop for FakeSyncServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

fn check_sync_key(headers: &HeaderMap) -> Result<(), StatusCode> {
    if headers
        .get("x-internal-auth-key")
        .and_then(|v| v.to_str().ok())
        != Some(INTERNAL_KEY)
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

async fn sync_exists(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> StatusCode {
    if let Err(code) = check_sync_key(&headers) {
        return code;
    }
    if state.rooms.lock().expect("lock").contains_key(&id) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn sync_metadata(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    if let Err(code) = check_sync_key(&headers) {
        return code.into_response();
    }
    let rooms = state.rooms.lock().expect("lock");
    let Some(entry) = rooms.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Json(json!({ "version_id": format!("v{}", entry.version_seq) })).into_response()
}

async fn sync_initialize(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    if let Err(code) = check_sync_key(&headers) {
        return code;
    }
    if body.len() < 4 {
        return StatusCode::BAD_REQUEST;
    }
    let len = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
    if body.len() != 4 + len {
        return StatusCode::BAD_REQUEST;
    }
    let mut rooms = state.rooms.lock().expect("lock");
    if rooms.contains_key(&id) {
        return StatusCode::CONFLICT;
    }
    let doc = LoroDoc::new();
    if doc.import(&body[4..]).is_err() {
        return StatusCode::BAD_REQUEST;
    }
    rooms.insert(
        id,
        SyncEntry {
            doc,
            version_seq: 1,
        },
    );
    StatusCode::OK
}

async fn sync_snapshot(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    if let Err(code) = check_sync_key(&headers) {
        return code.into_response();
    }
    state.snapshot_calls.fetch_add(1, Ordering::SeqCst);
    let rooms = state.rooms.lock().expect("lock");
    let Some(entry) = rooms.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let bytes = entry
        .doc
        .export(ExportMode::state_only(None))
        .expect("export state");
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        HeaderName::from_static("x-document-version"),
        HeaderValue::from_str(&format!("v{}", entry.version_seq)).expect("hdr"),
    );
    (StatusCode::OK, resp_headers, bytes).into_response()
}

#[derive(Serialize)]
struct SyncStateResp {
    snapshot: String,
    revision: String,
}

async fn sync_state(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<SyncStateResp>, StatusCode> {
    check_sync_key(&headers)?;
    if headers.get(AUTHORIZATION).is_none() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let rooms = state.rooms.lock().expect("lock");
    let entry = rooms.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    let snapshot = entry.doc.export(ExportMode::Snapshot).expect("snap");
    let revision = entry.doc.oplog_vv().encode();
    Ok(Json(SyncStateResp {
        snapshot: BASE64_STANDARD.encode(snapshot),
        revision: BASE64_STANDARD.encode(revision),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncUpdateReq {
    expected_revision: String,
    update: String,
}

#[derive(Serialize)]
struct SyncUpdateResp {
    revision: String,
    applied: bool,
}

async fn sync_update(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SyncUpdateReq>,
) -> Result<Json<SyncUpdateResp>, StatusCode> {
    check_sync_key(&headers)?;
    if headers.get(AUTHORIZATION).is_none() {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let prev = state.forced_conflicts.load(Ordering::SeqCst);
    if prev > 0
        && state
            .forced_conflicts
            .compare_exchange(prev, prev - 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        return Err(StatusCode::CONFLICT);
    }
    let expected = BASE64_STANDARD
        .decode(&req.expected_revision)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let update = BASE64_STANDARD
        .decode(&req.update)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut rooms = state.rooms.lock().expect("lock");
    let entry = rooms.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    if entry.doc.oplog_vv().encode() != expected {
        return Err(StatusCode::CONFLICT);
    }
    entry
        .doc
        .import(&update)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    entry.version_seq += 1;
    Ok(Json(SyncUpdateResp {
        revision: BASE64_STANDARD.encode(entry.doc.oplog_vv().encode()),
        applied: true,
    }))
}

#[derive(Deserialize)]
struct SyncCopyReq {
    target_document_id: String,
}

async fn sync_copy(
    State(state): State<Arc<FakeSyncState>>,
    Path(src_id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SyncCopyReq>,
) -> StatusCode {
    if let Err(code) = check_sync_key(&headers) {
        return code;
    }
    let mut rooms = state.rooms.lock().expect("lock");
    let Some(src) = rooms.get(&src_id) else {
        return StatusCode::NOT_FOUND;
    };
    let snap = src.doc.export(ExportMode::Snapshot).expect("snap");
    let copied = LoroDoc::new();
    copied.import(&snap).expect("import");
    rooms.insert(
        req.target_document_id,
        SyncEntry {
            doc: copied,
            version_seq: 1,
        },
    );
    StatusCode::OK
}

async fn sync_delete(
    State(state): State<Arc<FakeSyncState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> StatusCode {
    if let Err(code) = check_sync_key(&headers) {
        return code;
    }
    state.rooms.lock().expect("lock").remove(&id);
    StatusCode::OK
}

// --- Minimal valid OOXML fixtures ---

fn build_xlsx_fixture() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let wb_path = PartPath::parse("/xl/workbook.xml").expect("wb");
    let sheet_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("sheet");
    let img_path = PartPath::parse("/xl/media/image1.png").expect("img");
    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("ct"))
        .expect("default");
    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Summary" sheetId="1" r:id="rId1"/></sheets>"#,
        r#"</workbook>"#
    );
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Revenue</t></is></c></row></sheetData>"#,
        r#"</worksheet>"#
    );
    pkg.write_part(
        wb_path.clone(),
        wb_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKBOOK_CONTENT_TYPE).expect("ct")),
    )
    .expect("wb");
    pkg.write_part(
        sheet_path.clone(),
        sheet_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKSHEET_CONTENT_TYPE).expect("ct")),
    )
    .expect("sheet");
    pkg.write_part(
        img_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 5, 6, 7],
        None,
    )
    .expect("img");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &wb_path, None);
    pkg.set_rels(&pkg_rels);
    let mut wb_rels = Relationships::empty(RelSource::Part(wb_path));
    wb_rels.add_internal(
        RelType::parse(WORKSHEET_REL_TYPE).expect("rel"),
        &sheet_path,
        None,
    );
    pkg.set_rels(&wb_rels);
    let mut sh_rels = Relationships::empty(RelSource::Part(sheet_path));
    sh_rels.add_internal(RelType::parse(IMAGE_REL).expect("rel"), &img_path, None);
    pkg.set_rels(&sh_rels);
    pkg.save().expect("save xlsx")
}

fn build_pptx_fixture() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("pres");
    let slide_path = PartPath::parse("/ppt/slides/slide1.xml").expect("slide");
    let pres_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst>"#,
        r#"</p:presentation>"#
    );
    let slide_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Deck Title</a:t></a:r></a:p></p:txBody>"#,
        r#"</p:sp></p:spTree></p:cSld></p:sld>"#
    );
    pkg.write_part(
        pres_path.clone(),
        pres_xml.as_bytes().to_vec(),
        Some(ContentType::parse(PRESENTATION_CONTENT_TYPE).expect("ct")),
    )
    .expect("pres");
    pkg.write_part(
        slide_path.clone(),
        slide_xml.as_bytes().to_vec(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("ct")),
    )
    .expect("slide");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &pres_path, None);
    pkg.set_rels(&pkg_rels);
    let mut pres_rels = Relationships::empty(RelSource::Part(pres_path));
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("rel"),
        &slide_path,
        None,
    );
    pkg.set_rels(&pres_rels);
    pkg.save().expect("save pptx")
}

fn build_docx_fixture() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("doc");
    let styles_path = PartPath::parse("/word/styles.xml").expect("styles");
    let img_path = PartPath::parse("/word/media/image1.png").expect("img");
    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("ct"))
        .expect("default");
    let doc_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<w:body><w:p><w:r><w:t>Hello Docx</w:t></w:r></w:p></w:body></w:document>"#
    );
    let styles_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#
    );
    pkg.write_part(
        doc_path.clone(),
        doc_xml.as_bytes().to_vec(),
        Some(ContentType::parse(DOCUMENT_CONTENT_TYPE).expect("ct")),
    )
    .expect("doc");
    pkg.write_part(
        styles_path.clone(),
        styles_xml.as_bytes().to_vec(),
        Some(ContentType::parse(STYLES_CONTENT_TYPE).expect("ct")),
    )
    .expect("styles");
    pkg.write_part(
        img_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 9, 8, 7],
        None,
    )
    .expect("img");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &doc_path, None);
    pkg.set_rels(&pkg_rels);
    let mut doc_rels = Relationships::empty(RelSource::Part(doc_path));
    doc_rels.add_internal(
        RelType::parse(STYLES_REL_TYPE).expect("rel"),
        &styles_path,
        None,
    );
    doc_rels.add_internal(
        RelType::parse(IMAGE_REL_TYPE).expect("rel"),
        &img_path,
        None,
    );
    pkg.set_rels(&doc_rels);
    pkg.save().expect("save docx")
}

async fn seed_user(pool: &PgPool, macro_id: &str) {
    let uid = Uuid::now_v7();
    let email = macro_id.trim_start_matches("macro|");
    sqlx::raw_sql(&format!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ('{uid}', '{macro_id}', '{email}', 'stripe_{uid}');
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('{macro_id}', '{email}', '{uid}');
        "#
    ))
    .execute(pool)
    .await
    .expect("seed user");
}

async fn seed_versioned_doc(
    pool: &PgPool,
    doc_id: Uuid,
    file_type: &str,
    version_id: i64,
    viewer_id: Option<&str>,
) {
    let sp_id = Uuid::now_v7();
    let mut sql = format!(
        r#"
        INSERT INTO "Document" (id, owner, name, "fileType", uploaded, "contentState", "contentLocation")
        VALUES ('{doc_id}', '{OWNER_ID}', 'test.{file_type}', '{file_type}', true, 'ready', 'object_storage');
        INSERT INTO "DocumentInstance" (id, "documentId", sha)
        VALUES ({version_id}, '{doc_id}', '0000000000000000000000000000000000000000000000000000000000000000');
        INSERT INTO "SharePermission" (id) VALUES ('{sp_id}');
        INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
        VALUES ('{doc_id}', '{sp_id}');
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('{doc_id}', 'document', '{OWNER_ID}', 'user', 'owner');
        "#
    );
    if let Some(viewer) = viewer_id {
        sql.push_str(&format!(
            r#"
            INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            VALUES ('{doc_id}', 'document', '{viewer}', 'user', 'view');
            "#
        ));
    }
    sqlx::raw_sql(&sql)
        .execute(pool)
        .await
        .expect("seed document");
}

async fn seed_docx_bom_doc(pool: &PgPool, doc_id: Uuid, s3: &FakeS3Server, docx_bytes: &[u8]) {
    let sp_id = Uuid::now_v7();
    let mut bom_sql = format!(
        r#"
        INSERT INTO "Document" (id, owner, name, "fileType", uploaded, "contentState", "contentLocation")
        VALUES ('{doc_id}', '{OWNER_ID}', 'test.docx', 'docx', true, 'ready', 'docx_bom_parts');
        INSERT INTO "DocumentBom" (id, "documentId")
        VALUES (9001, '{doc_id}');
        INSERT INTO "SharePermission" (id) VALUES ('{sp_id}');
        INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
        VALUES ('{doc_id}', '{sp_id}');
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('{doc_id}', 'document', '{OWNER_ID}', 'user', 'owner');
        "#
    );
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(docx_bytes)).expect("open docx zip");
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).expect("zip entry");
        if entry.is_dir() {
            continue;
        }
        let rel_path = entry
            .name()
            .expect("zip entry name")
            .trim_start_matches('/')
            .to_owned();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).expect("read zip entry");
        let sha = Sha256Hex::digest(&bytes);
        s3.put_raw(sha.as_str(), "application/octet-stream", bytes);
        bom_sql.push_str(&format!(
            r#"
            INSERT INTO "BomPart" ("documentBomId", path, sha)
            VALUES (9001, '{rel_path}', '{}');
            "#,
            sha.as_str()
        ));
    }
    sqlx::raw_sql(&bom_sql)
        .execute(pool)
        .await
        .expect("seed docx bom");
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn full_office_runtime_lifecycle_over_real_postgres_fake_sync_and_fake_s3(pool: PgPool) {
    seed_user(&pool, OWNER_ID).await;
    seed_user(&pool, VIEWER_ID).await;
    seed_user(&pool, OUTSIDER_ID).await;

    let s3_server = FakeS3Server::start().await;
    let sync_server = FakeSyncServer::start().await;
    let s3_client = s3_server.client();
    let sync_client = sync_server.client();

    let owner = Owner::User(MacroUserIdStr::try_from(OWNER_ID.to_owned()).expect("owner"));
    let xlsm_id = Uuid::now_v7();
    let pptx_id = Uuid::now_v7();
    let docx_id = Uuid::now_v7();

    let xlsm_v0 = build_xlsx_fixture();
    let pptx_v0 = build_pptx_fixture();
    let docx_v0 = build_docx_fixture();

    // Seed real Postgres rows + immutable v0 S3 archives.
    seed_versioned_doc(&pool, xlsm_id, "xlsm", 101, Some(VIEWER_ID)).await;
    let xlsm_v0_key = build_cloud_storage_bucket_document_key(&owner, &xlsm_id.to_string(), 101);
    s3_server.put_raw(&xlsm_v0_key, "application/octet-stream", xlsm_v0.clone());

    seed_versioned_doc(&pool, pptx_id, "pptx", 102, None).await;
    let pptx_v0_key = build_cloud_storage_bucket_document_key(&owner, &pptx_id.to_string(), 102);
    s3_server.put_raw(&pptx_v0_key, "application/octet-stream", pptx_v0.clone());

    seed_docx_bom_doc(&pool, docx_id, &s3_server, &docx_v0).await;

    let registrar = OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(pool.clone())));
    let pg_doc_repo = PgDocumentRepo::new(pool.clone(), registrar);
    let access_service = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));

    let office_runtime = Arc::new(OfficeDocumentRuntime::with_executor(
        DocumentsCoreOfficeRepo::new(pg_doc_repo.clone()),
        S3LegacyOfficeArchive::new(pool.clone(), s3_client.clone(), TEST_BUCKET),
        SyncServiceOfficeRoom::with_migration_jwt_secret(
            sync_client.clone(),
            JWT_SECRET.to_owned(),
        ),
        OfficeAssetOrchestrator::new(DocumentS3AssetBlobStore::new(
            s3_client.clone(),
            TEST_BUCKET,
        )),
        TokioBlockingComputeExecutor::default(),
    ));

    let app = office_runtime_router(OfficeRuntimeRouterState {
        runtime: Arc::clone(&office_runtime),
        documents: Arc::new(PgDocLookup(pg_doc_repo.clone())),
        access_service: Arc::clone(&access_service),
        authorization_state: MacroAuthorizationState::new(Arc::new(TestAuthService)),
        sync_service_jwt_secret: Arc::new(JWT_SECRET.to_owned()),
    });

    // 1. Lazy v0 upgrades for .xlsm, .pptx, .docx update Postgres to SyncService & keep v0 untouched.
    for (doc_id, expected_fmt) in [
        (xlsm_id, OfficeDocumentFormatDto::Xlsm),
        (pptx_id, OfficeDocumentFormatDto::Pptx),
        (docx_id, OfficeDocumentFormatDto::Docx),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/{doc_id}/office/open"))
                    .header(AUTHORIZATION, format!("Bearer {OWNER_JWT}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        let opened: OpenOfficeDocumentResponse = serde_json::from_slice(&body).expect("json");
        assert_eq!(opened.outcome, OfficeOpenOutcomeDto::Upgraded);
        assert_eq!(opened.format, expected_fmt);
        assert_eq!(
            opened.content_location,
            DocumentContentLocation::SyncService
        );

        let persisted = pg_doc_repo
            .get_persisted_document_content(&doc_id.to_string())
            .await
            .expect("db content");
        assert_eq!(
            persisted,
            Some(DocumentContent::ready(DocumentContentLocation::SyncService))
        );
    }
    assert_eq!(
        s3_server.get_raw(&xlsm_v0_key).as_deref(),
        Some(xlsm_v0.as_slice()),
        "v0 .xlsm archive must stay byte-identical"
    );
    assert_eq!(
        s3_server.get_raw(&pptx_v0_key).as_deref(),
        Some(pptx_v0.as_slice()),
        "v0 .pptx archive must stay byte-identical"
    );

    // 2. Projection + 409 CAS retry edit over HTTP with real EntityAccessServiceImpl.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/{xlsm_id}/office/projection"))
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let proj_json: serde_json::Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(
        proj_json["format"], "xlsm",
        "GET /office/projection must preserve xlsm format"
    );
    let sheet_id = proj_json["projection"]["sheets"][0]["sheet_id"]
        .as_str()
        .expect("sheet_id")
        .to_owned();

    sync_server.force_conflicts(1);
    let edit_body = serde_json::to_vec(&json!({
        "operation": {
            "format": "sheets",
            "op": {
                "SetCell": {
                    "sheet_id": sheet_id,
                    "cell": "B1",
                    "value": { "Text": "Postgres Integrated" }
                }
            }
        }
    }))
    .expect("json");

    // Viewer is denied edit access (401 from DocumentAccessExtractor).
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/{xlsm_id}/office/edits"))
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(edit_body.clone()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // Owner succeeds after 409 CAS retry.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/{xlsm_id}/office/edits"))
                .header(AUTHORIZATION, format!("Bearer {OWNER_JWT}"))
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(edit_body))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.expect("body").to_bytes();
    let edited: ApplyOfficeEditResponse = serde_json::from_slice(&body).expect("json");
    assert_eq!(edited.format, OfficeDocumentFormatDto::Xlsm);

    // 3. Asset upload + authenticated download (PNG inline, SVG/HTML attachment, IDOR 404, 401).
    let png_payload = b"\x89PNG\r\n\x1a\npg-asset".to_vec();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/{xlsm_id}/office/assets"))
                .header(AUTHORIZATION, format!("Bearer {OWNER_JWT}"))
                .header(CONTENT_TYPE, "image/png")
                .body(Body::from(png_payload.clone()))
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    let uploaded_png: UploadOfficeAssetResponse =
        serde_json::from_slice(&resp.into_body().collect().await.expect("b").to_bytes())
            .expect("json");

    // Viewer downloads PNG inline with hardened headers.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/{xlsm_id}/office/assets/{}", uploaded_png.sha256))
                .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get(CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(resp.headers().get(CONTENT_DISPOSITION).unwrap(), "inline");
    assert_eq!(
        resp.headers().get(CACHE_CONTROL).unwrap(),
        ASSET_CACHE_CONTROL
    );
    assert_eq!(
        resp.headers().get(X_CONTENT_TYPE_OPTIONS).unwrap(),
        ASSET_NOSNIFF
    );
    assert_eq!(
        resp.headers().get(CONTENT_SECURITY_POLICY).unwrap(),
        ASSET_CONTENT_SECURITY_POLICY
    );
    assert_eq!(
        resp.into_body()
            .collect()
            .await
            .expect("b")
            .to_bytes()
            .as_ref(),
        png_payload.as_slice()
    );

    // Cross-doc IDOR: owner of pptx_id cannot read xlsm_id's blob -> 404.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/{pptx_id}/office/assets/{}", uploaded_png.sha256))
                .header(AUTHORIZATION, format!("Bearer {OWNER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // Outsider cannot read xlsm_id's blob -> 401.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/{xlsm_id}/office/assets/{}", uploaded_png.sha256))
                .header(AUTHORIZATION, format!("Bearer {OUTSIDER_JWT}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("resp");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // SVG & HTML forced to application/octet-stream + attachment.
    for (ct, data) in [
        ("image/svg+xml", b"<svg onload=alert(1)/>".as_slice()),
        (
            "text/html",
            b"<html><script>alert(1)</script></html>".as_slice(),
        ),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/{xlsm_id}/office/assets"))
                    .header(AUTHORIZATION, format!("Bearer {OWNER_JWT}"))
                    .header(CONTENT_TYPE, ct)
                    .body(Body::from(data.to_vec()))
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        let uploaded: UploadOfficeAssetResponse =
            serde_json::from_slice(&resp.into_body().collect().await.expect("b").to_bytes())
                .expect("json");
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/{xlsm_id}/office/assets/{}", uploaded.sha256))
                    .header(AUTHORIZATION, format!("Bearer {VIEWER_JWT}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers().get(CONTENT_TYPE).unwrap(),
            "application/octet-stream"
        );
        assert_eq!(
            resp.headers().get(CONTENT_DISPOSITION).unwrap(),
            "attachment"
        );
    }

    // 4. Full-parity export + version-keyed S3 cache hit.
    let owner_receipt = EntityAccessReceipt::<ViewAccessLevel>::try_new(
        EntityAccessAuth::Authenticated(
            MacroUserIdStr::try_from(OWNER_ID.to_owned()).expect("owner"),
        ),
        Entity {
            entity_id: xlsm_id.to_string(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        },
    )
    .expect("receipt");

    let (fmt, ext, ver) = office_runtime
        .room_version_if_synced(&owner_receipt)
        .await
        .expect("version")
        .expect("synced version");
    assert_eq!(fmt, OfficeFormat::Sheets);
    assert_eq!(ext, "xlsm");
    let cache_key = office_export_cache_key(&xlsm_id.to_string(), &ver, ext);
    assert!(cache_key.ends_with(".xlsm"));
    assert!(s3_server.get_raw(&cache_key).is_none());

    let snaps_before = sync_server.snapshot_calls();
    let SyncedOfficeExport::Exported(exported) = office_runtime
        .export_synced_office_file_if_unified(&owner_receipt)
        .await
        .expect("export")
    else {
        panic!("expected unified export");
    };
    assert_eq!(sync_server.snapshot_calls(), snaps_before + 1);
    assert_eq!(exported.extension, "xlsm");
    let opened_xlsm = check_package_invariants(&exported.bytes, "exported_xlsm").expect("valid");
    let sheet_bytes = opened_xlsm
        .read_part(&PartPath::parse("/xl/worksheets/sheet1.xml").expect("p"))
        .expect("sheet");
    let sheet_xml = std::str::from_utf8(sheet_bytes.as_ref()).expect("utf8");
    assert!(sheet_xml.contains("Postgres Integrated"));

    // Store in version-keyed S3 cache; second export hits cache via room_version_if_synced without
    // fetching snapshot again.
    s3_server.put_raw(&cache_key, exported.content_type.as_str(), exported.bytes);
    let (_, ext2, ver2) = office_runtime
        .room_version_if_synced(&owner_receipt)
        .await
        .expect("version2")
        .expect("synced2");
    assert!(
        s3_server
            .get_raw(&office_export_cache_key(&xlsm_id.to_string(), &ver2, ext2))
            .is_some()
    );
    assert_eq!(sync_server.snapshot_calls(), snaps_before + 1);

    // No-op DOCX export still matches original v0 OPC parts byte-for-byte.
    let docx_receipt = EntityAccessReceipt::<ViewAccessLevel>::try_new(
        EntityAccessAuth::Authenticated(
            MacroUserIdStr::try_from(OWNER_ID.to_owned()).expect("owner"),
        ),
        Entity {
            entity_id: docx_id.to_string(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        },
    )
    .expect("receipt");
    let SyncedOfficeExport::Exported(exported_docx) = office_runtime
        .export_synced_office_file_if_unified(&docx_receipt)
        .await
        .expect("docx export")
    else {
        panic!("expected docx export");
    };
    let docx_before = check_package_invariants(&docx_v0, "docx_v0").expect("v0");
    let docx_after = check_package_invariants(&exported_docx.bytes, "docx_out").expect("out");
    assert!(diff_packages(&docx_before, &docx_after).is_empty());

    // 5. Copy synced office assets + room isolation, then verify delete_document cleans up source
    //    `office-assets/{doc_id}/*` without touching the copy!
    let copy_id = Uuid::now_v7();
    let s3_upload_adapter = S3UploadUrlAdapter::new(s3_client.clone(), TEST_BUCKET, TEST_BUCKET);
    sync_client
        .copy_document(&xlsm_id.to_string(), &copy_id.to_string(), None)
        .await
        .expect("copy sync room");
    s3_upload_adapter
        .copy_office_assets(&xlsm_id.to_string(), &copy_id.to_string())
        .await
        .expect("copy office assets");

    assert!(sync_server.has_room(&copy_id.to_string()));
    let src_asset_keys = s3_server.keys_with_prefix(&office_asset_prefix(&xlsm_id.to_string()));
    let dst_asset_keys = s3_server.keys_with_prefix(&office_asset_prefix(&copy_id.to_string()));
    assert!(
        !src_asset_keys.is_empty(),
        "source document must have staged office assets"
    );
    assert_eq!(
        src_asset_keys.len(),
        dst_asset_keys.len(),
        "copy must isolate every office asset under destination prefix"
    );

    // 6. delete_document removes `office-assets/{xlsm_id}/*` while leaving copy's assets intact.
    crate::service::s3::delete::delete_document(
        &s3_client,
        TEST_BUCKET,
        &owner,
        &xlsm_id.to_string(),
    )
    .await
    .expect("delete_document");

    assert!(
        s3_server
            .keys_with_prefix(&office_asset_prefix(&xlsm_id.to_string()))
            .is_empty(),
        "delete_document must remove all office-assets for deleted document"
    );
    assert_eq!(
        s3_server
            .keys_with_prefix(&office_asset_prefix(&copy_id.to_string()))
            .len(),
        dst_asset_keys.len(),
        "copied document office-assets must remain untouched after source deletion"
    );
}
