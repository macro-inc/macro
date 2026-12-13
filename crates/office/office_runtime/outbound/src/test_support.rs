//! Real local `TcpListener` fake `sync_service` and private S3 HTTP servers
//! for outbound integration tests.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, ETAG, HeaderName};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, head, post};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::STANDARD};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::user_id::MacroUserIdStr;
use office_assets_outbound::DocumentS3AssetBlobStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sync_service_client::SyncServiceClient;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::sync_room::SyncServiceOfficeRoom;

pub(crate) const TEST_INTERNAL_AUTH_KEY: &str = "test-internal-auth-key";
pub(crate) const TEST_BEARER_TOKEN: &str = "test-scoped-document-jwt";
const TEST_ASSET_BUCKET: &str = "test-office-asset-bucket";
const DOCUMENT_VERSION_HEADER: &str = "x-document-version";

struct SyncRoomEntry {
    doc: LoroDoc,
    version_seq: usize,
}

#[derive(Default)]
struct SyncServerState {
    rooms: Mutex<HashMap<String, SyncRoomEntry>>,
    recorded_bearers: Mutex<Vec<String>>,
    remaining_forced_conflicts: AtomicUsize,
    forced_snapshot_status: Mutex<Option<StatusCode>>,
    init_calls: AtomicUsize,
    update_calls: AtomicUsize,
}

pub(crate) struct FakeSyncServer {
    addr: SocketAddr,
    state: Arc<SyncServerState>,
    handle: JoinHandle<()>,
}

impl FakeSyncServer {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake sync listener");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(SyncServerState::default());

        let router = Router::new()
            .route("/document/{id}/exists", head(handle_exists))
            .route("/document/{id}/metadata", get(handle_metadata))
            .route("/document/{id}/initialize", post(handle_initialize))
            .route("/document/{id}/snapshot", post(handle_snapshot))
            .route("/document/{id}/state", get(handle_state))
            .route("/document/{id}/update", post(handle_update))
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

    pub(crate) fn room(&self) -> SyncServiceOfficeRoom {
        let client = SyncServiceClient::new_without_redirects(
            TEST_INTERNAL_AUTH_KEY.to_owned(),
            format!("http://{}", self.addr),
        );
        SyncServiceOfficeRoom::new(client)
    }

    pub(crate) fn recorded_bearers(&self) -> Vec<String> {
        self.state.recorded_bearers.lock().expect("lock").clone()
    }

    pub(crate) fn force_conflicts(&self, count: usize) {
        self.state
            .remaining_forced_conflicts
            .store(count, Ordering::SeqCst);
    }

    pub(crate) fn force_snapshot_status(&self, status: Option<StatusCode>) {
        *self.state.forced_snapshot_status.lock().expect("lock") = status;
    }

    pub(crate) fn init_calls(&self) -> usize {
        self.state.init_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn update_calls(&self) -> usize {
        self.state.update_calls.load(Ordering::SeqCst)
    }
}

impl Drop for FakeSyncServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

fn check_internal_auth(headers: &HeaderMap) -> Result<(), StatusCode> {
    let actual = headers
        .get("x-internal-auth-key")
        .and_then(|v| v.to_str().ok());
    if actual != Some(TEST_INTERNAL_AUTH_KEY) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

fn check_bearer_auth(headers: &HeaderMap, state: &SyncServerState) -> Result<(), StatusCode> {
    let header = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let token = header
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;
    state
        .recorded_bearers
        .lock()
        .expect("lock")
        .push(token.to_owned());
    if token != TEST_BEARER_TOKEN {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

async fn handle_exists(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> StatusCode {
    if let Err(code) = check_internal_auth(&headers) {
        return code;
    }
    if state.rooms.lock().expect("lock").contains_key(&id) {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    }
}

async fn handle_metadata(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    if let Err(code) = check_internal_auth(&headers) {
        return code.into_response();
    }
    let rooms = state.rooms.lock().expect("lock");
    let Some(entry) = rooms.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Json(json!({ "version_id": format!("ver-{}", entry.version_seq) })).into_response()
}

async fn handle_initialize(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    if let Err(code) = check_internal_auth(&headers) {
        return code;
    }
    state.init_calls.fetch_add(1, Ordering::SeqCst);

    if body.len() < 4 {
        return StatusCode::BAD_REQUEST;
    }
    let len = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
    if body.len() != 4 + len {
        return StatusCode::BAD_REQUEST;
    }
    let snapshot = &body[4..];

    let mut rooms = state.rooms.lock().expect("lock");
    if rooms.contains_key(&id) {
        return StatusCode::CONFLICT;
    }
    let doc = LoroDoc::new();
    if doc.import(snapshot).is_err() {
        return StatusCode::BAD_REQUEST;
    }
    rooms.insert(
        id,
        SyncRoomEntry {
            doc,
            version_seq: 1,
        },
    );
    StatusCode::OK
}

#[derive(Deserialize)]
struct SnapshotReq {
    mode: String,
}

async fn handle_snapshot(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<SnapshotReq>,
) -> axum::response::Response {
    if let Err(code) = check_internal_auth(&headers) {
        return code.into_response();
    }
    if let Some(status) = *state.forced_snapshot_status.lock().expect("lock") {
        return status.into_response();
    }
    if req.mode != "state" {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let rooms = state.rooms.lock().expect("lock");
    let Some(entry) = rooms.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let bytes = match entry.doc.export(ExportMode::state_only(None)) {
        Ok(bytes) => bytes,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        HeaderName::from_static(DOCUMENT_VERSION_HEADER),
        HeaderValue::from_str(&format!("ver-{}", entry.version_seq)).expect("valid header"),
    );
    (StatusCode::OK, resp_headers, bytes).into_response()
}

#[derive(Serialize)]
struct StateResp {
    snapshot: String,
    revision: String,
}

async fn handle_state(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<StateResp>, StatusCode> {
    check_internal_auth(&headers)?;
    check_bearer_auth(&headers, &state)?;
    let rooms = state.rooms.lock().expect("lock");
    let entry = rooms.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    let snapshot = entry
        .doc
        .export(ExportMode::Snapshot)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let revision = entry.doc.oplog_vv().encode();
    Ok(Json(StateResp {
        snapshot: STANDARD.encode(snapshot),
        revision: STANDARD.encode(revision),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateReq {
    expected_revision: String,
    update: String,
}

#[derive(Serialize)]
struct UpdateResp {
    revision: String,
    applied: bool,
}

async fn handle_update(
    State(state): State<Arc<SyncServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateReq>,
) -> Result<Json<UpdateResp>, StatusCode> {
    check_internal_auth(&headers)?;
    check_bearer_auth(&headers, &state)?;
    state.update_calls.fetch_add(1, Ordering::SeqCst);

    let prev = state.remaining_forced_conflicts.load(Ordering::SeqCst);
    if prev > 0
        && state
            .remaining_forced_conflicts
            .compare_exchange(prev, prev - 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        return Err(StatusCode::CONFLICT);
    }

    let expected = STANDARD
        .decode(&req.expected_revision)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let update = STANDARD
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
    Ok(Json(UpdateResp {
        revision: STANDARD.encode(entry.doc.oplog_vv().encode()),
        applied: true,
    }))
}

#[derive(Default)]
struct FakeAssetS3State {
    objects: Mutex<HashMap<String, (String, Vec<u8>)>>,
    put_calls: AtomicUsize,
    get_calls: AtomicUsize,
}

pub(crate) struct FakeAssetS3Server {
    addr: SocketAddr,
    state: Arc<FakeAssetS3State>,
    handle: JoinHandle<()>,
}

impl FakeAssetS3Server {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake asset S3 listener");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(FakeAssetS3State::default());

        let router = Router::new()
            .route("/{bucket}/{*key}", get(handle_s3_get).put(handle_s3_put))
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

    pub(crate) fn store(&self) -> DocumentS3AssetBlobStore {
        let config = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new(
                "test-access-key",
                "test-secret-key",
                None,
                None,
                "office-runtime-test",
            ))
            .endpoint_url(format!("http://{}", self.addr))
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .build();
        DocumentS3AssetBlobStore::new(aws_sdk_s3::Client::from_conf(config), TEST_ASSET_BUCKET)
    }

    pub(crate) fn upload_calls(&self) -> usize {
        self.state.put_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn download_calls(&self) -> usize {
        self.state.get_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .state
            .objects
            .lock()
            .expect("lock")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }
}

impl Drop for FakeAssetS3Server {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_s3_put(
    State(state): State<Arc<FakeAssetS3State>>,
    Path((bucket, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if bucket != TEST_ASSET_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    state.put_calls.fetch_add(1, Ordering::SeqCst);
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

async fn handle_s3_get(
    State(state): State<Arc<FakeAssetS3State>>,
    Path((bucket, key)): Path<(String, String)>,
) -> impl IntoResponse {
    if bucket != TEST_ASSET_BUCKET {
        return StatusCode::NOT_FOUND.into_response();
    }
    state.get_calls.fetch_add(1, Ordering::SeqCst);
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

pub(crate) fn test_actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("actor@example.com").expect("valid actor")
}

pub(crate) fn test_token() -> DocumentPermissionToken {
    DocumentPermissionToken::from(TEST_BEARER_TOKEN.to_owned())
}
