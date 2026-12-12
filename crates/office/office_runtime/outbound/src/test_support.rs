//! Real local `TcpListener` fake `sync_service` and `static_file_service` HTTP servers
//! for outbound integration tests.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::header::{AUTHORIZATION, HeaderName};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, head, post, put};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::STANDARD};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::user_id::MacroUserIdStr;
use office_assets_outbound::StaticFileAssetBlobStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use static_file_service_client::{
    INTERNAL_ACCESS_HEADER as SFS_AUTH_HEADER, INTERNAL_MACRO_USER_ID_HEADER,
    StaticFileServiceClient,
};
use sync_service_client::SyncServiceClient;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::sync_room::SyncServiceOfficeRoom;

pub(crate) const TEST_INTERNAL_AUTH_KEY: &str = "test-internal-auth-key";
pub(crate) const TEST_BEARER_TOKEN: &str = "test-scoped-document-jwt";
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
    let new_rev = entry.doc.oplog_vv().encode();
    Ok(Json(UpdateResp {
        revision: STANDARD.encode(new_rev),
        applied: true,
    }))
}

#[derive(Debug, Deserialize)]
struct PutFileBody {
    file_name: String,
    content_type: Option<String>,
}

#[derive(Default)]
struct SfsServerState {
    base_url: Mutex<String>,
    next_id: AtomicUsize,
    upload_calls: AtomicUsize,
    download_calls: AtomicUsize,
    owners: Mutex<Vec<String>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
}

pub(crate) struct FakeStaticFileServer {
    addr: SocketAddr,
    state: Arc<SfsServerState>,
    handle: JoinHandle<()>,
}

impl FakeStaticFileServer {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local fake SFS listener");
        let addr = listener.local_addr().expect("local addr");
        let base_url = format!("http://{addr}");

        let state = Arc::new(SfsServerState::default());
        *state.base_url.lock().expect("lock") = base_url;

        let router = Router::new()
            .route("/internal/file", put(handle_sfs_reserve))
            .route("/upload/{id}", put(handle_sfs_upload))
            .route("/file/{id}", get(handle_sfs_download))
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

    pub(crate) fn store(&self) -> StaticFileAssetBlobStore {
        let client = StaticFileServiceClient::try_new_without_redirects(
            TEST_INTERNAL_AUTH_KEY.to_owned(),
            format!("http://{}", self.addr),
        )
        .expect("build guarded client");
        StaticFileAssetBlobStore::new(client)
    }

    pub(crate) fn upload_calls(&self) -> usize {
        self.state.upload_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn download_calls(&self) -> usize {
        self.state.download_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn recorded_owners(&self) -> Vec<String> {
        self.state.owners.lock().expect("lock").clone()
    }
}

impl Drop for FakeStaticFileServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_sfs_reserve(
    State(state): State<Arc<SfsServerState>>,
    headers: HeaderMap,
    Json(body): Json<PutFileBody>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let auth = headers.get(SFS_AUTH_HEADER).and_then(|v| v.to_str().ok());
    if auth != Some(TEST_INTERNAL_AUTH_KEY) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let _ = (&body.file_name, &body.content_type);
    if let Some(owner) = headers
        .get(INTERNAL_MACRO_USER_ID_HEADER)
        .and_then(|v| v.to_str().ok())
    {
        state.owners.lock().expect("lock").push(owner.to_owned());
    }
    let seq = state.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let id = format!("sfs-blob-{seq}");
    let base_url = state.base_url.lock().expect("lock").clone();
    Ok(Json(json!({
        "upload_url": format!("{base_url}/upload/{id}"),
        "file_location": format!("{base_url}/file/{id}"),
        "id": id,
    })))
}

async fn handle_sfs_upload(
    State(state): State<Arc<SfsServerState>>,
    Path(id): Path<String>,
    body: Bytes,
) -> StatusCode {
    state.upload_calls.fetch_add(1, Ordering::SeqCst);
    state.blobs.lock().expect("lock").insert(id, body.to_vec());
    StatusCode::OK
}

async fn handle_sfs_download(
    State(state): State<Arc<SfsServerState>>,
    Path(id): Path<String>,
) -> Result<Vec<u8>, StatusCode> {
    state.download_calls.fetch_add(1, Ordering::SeqCst);
    state
        .blobs
        .lock()
        .expect("lock")
        .get(&id)
        .cloned()
        .ok_or(StatusCode::NOT_FOUND)
}

pub(crate) fn test_actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("actor@example.com").expect("valid user id")
}

pub(crate) fn test_token() -> DocumentPermissionToken {
    DocumentPermissionToken::from(TEST_BEARER_TOKEN.to_owned())
}
