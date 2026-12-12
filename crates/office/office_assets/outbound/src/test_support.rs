//! Real local `TcpListener` fake `static_file_service` HTTP server for outbound integration tests.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use serde_json::json;
use static_file_service_client::{
    INTERNAL_ACCESS_HEADER, INTERNAL_MACRO_USER_ID_HEADER, StaticFileServiceClient,
};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::sfs_store::StaticFileAssetBlobStore;

pub(crate) const TEST_AUTH_KEY: &str = "test-internal-auth-key";

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RecordedReserve {
    pub(crate) file_name: String,
    pub(crate) content_type: Option<String>,
    pub(crate) owner_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PutFileBody {
    file_name: String,
    content_type: Option<String>,
}

#[derive(Default)]
struct ServerState {
    base_url: Mutex<String>,
    next_id: AtomicUsize,
    reserve_calls: AtomicUsize,
    upload_calls: AtomicUsize,
    download_calls: AtomicUsize,
    forced_next_id: Mutex<Option<String>>,
    reserves: Mutex<Vec<RecordedReserve>>,
    blobs: Mutex<HashMap<String, Vec<u8>>>,
}

pub(crate) struct FakeStaticFileServer {
    addr: SocketAddr,
    state: Arc<ServerState>,
    handle: JoinHandle<()>,
}

impl FakeStaticFileServer {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local fake SFS listener");
        let addr = listener.local_addr().expect("local addr");
        let base_url = format!("http://{addr}");

        let state = Arc::new(ServerState::default());
        *state.base_url.lock().expect("lock") = base_url;

        let router = Router::new()
            .route("/internal/file", put(handle_reserve))
            .route("/upload/{id}", put(handle_upload))
            .route("/file/{id}", get(handle_download))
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

    pub(crate) fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub(crate) fn store(&self) -> StaticFileAssetBlobStore {
        let client = StaticFileServiceClient::try_new_without_redirects(
            TEST_AUTH_KEY.to_owned(),
            self.base_url(),
        )
        .expect("build guarded client");
        StaticFileAssetBlobStore::new(client)
    }

    pub(crate) fn reserve_calls(&self) -> usize {
        self.state.reserve_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn upload_calls(&self) -> usize {
        self.state.upload_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn download_calls(&self) -> usize {
        self.state.download_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn recorded_reserves(&self) -> Vec<RecordedReserve> {
        self.state.reserves.lock().expect("lock").clone()
    }

    pub(crate) fn tamper(&self, file_id: &str, bytes: Vec<u8>) {
        self.state
            .blobs
            .lock()
            .expect("lock")
            .insert(file_id.to_owned(), bytes);
    }

    pub(crate) fn force_next_id(&self, id: &str) {
        *self.state.forced_next_id.lock().expect("lock") = Some(id.to_owned());
    }
}

impl Drop for FakeStaticFileServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_reserve(
    State(state): State<Arc<ServerState>>,
    headers: HeaderMap,
    Json(body): Json<PutFileBody>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let auth = headers
        .get(INTERNAL_ACCESS_HEADER)
        .and_then(|v| v.to_str().ok());
    if auth != Some(TEST_AUTH_KEY) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let owner_id = headers
        .get(INTERNAL_MACRO_USER_ID_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    state.reserve_calls.fetch_add(1, Ordering::SeqCst);
    state.reserves.lock().expect("lock").push(RecordedReserve {
        file_name: body.file_name,
        content_type: body.content_type,
        owner_id,
    });

    let seq = state.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let id = state
        .forced_next_id
        .lock()
        .expect("lock")
        .take()
        .unwrap_or_else(|| format!("sfs-blob-{seq}"));
    let upload_slot = if id.contains('/') {
        format!("slot-{seq}")
    } else {
        id.clone()
    };
    let base_url = state.base_url.lock().expect("lock").clone();

    Ok(Json(json!({
        "upload_url": format!("{base_url}/upload/{upload_slot}"),
        "file_location": format!("{base_url}/file/{upload_slot}"),
        "id": id,
    })))
}

async fn handle_upload(
    State(state): State<Arc<ServerState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    if !headers.contains_key("content-length") {
        return StatusCode::LENGTH_REQUIRED;
    }
    state.upload_calls.fetch_add(1, Ordering::SeqCst);
    state.blobs.lock().expect("lock").insert(id, body.to_vec());
    StatusCode::OK
}

async fn handle_download(
    State(state): State<Arc<ServerState>>,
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

pub(crate) fn test_owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("user@example.com").expect("valid user id")
}
