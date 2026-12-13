//! Minimal local `TcpListener` fake S3 HTTP server for `DocumentS3AssetBlobStore`
//! and `BlockingAssetBridge` tests.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use office_assets_core::AssetDocumentScope;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::s3_store::{DocumentS3AssetBlobStore, office_asset_key};

pub(crate) const TEST_BUCKET: &str = "test-doc-bucket";

#[derive(Clone)]
pub(crate) struct FakeS3Entry {
    pub(crate) bytes: Vec<u8>,
    pub(crate) content_type: String,
    pub(crate) chunked_without_length: bool,
    pub(crate) fake_content_length: Option<u64>,
}

#[derive(Default)]
struct FakeS3State {
    objects: Mutex<BTreeMap<String, FakeS3Entry>>,
    fail_delete_keys: Mutex<std::collections::HashSet<String>>,
    list_page_size: AtomicUsize,
    put_calls: AtomicUsize,
    get_calls: AtomicUsize,
    copy_calls: AtomicUsize,
    delete_calls: AtomicUsize,
}

pub(crate) struct FakeS3Server {
    addr: SocketAddr,
    state: Arc<FakeS3State>,
    handle: JoinHandle<()>,
}

impl FakeS3Server {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake S3 listener");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(FakeS3State::default());

        let router = Router::new()
            .route(
                "/{bucket}",
                get(handle_list_objects).post(handle_bulk_delete),
            )
            .route(
                "/{bucket}/",
                get(handle_list_objects).post(handle_bulk_delete),
            )
            .route(
                "/{bucket}/{*key}",
                get(handle_get_object).put(handle_put_or_copy_object),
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

    pub(crate) fn client(&self) -> aws_sdk_s3::Client {
        let config = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new(
                "test-access-key",
                "test-secret-key",
                None,
                None,
                "office-assets-test",
            ))
            .endpoint_url(format!("http://{}", self.addr))
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .build();
        aws_sdk_s3::Client::from_conf(config)
    }

    pub(crate) fn store(&self) -> DocumentS3AssetBlobStore {
        DocumentS3AssetBlobStore::new(self.client(), TEST_BUCKET)
    }

    pub(crate) fn set_list_page_size(&self, page_size: usize) {
        self.state.list_page_size.store(page_size, Ordering::SeqCst);
    }

    pub(crate) fn fail_delete_key(&self, key: &str) {
        self.state
            .fail_delete_keys
            .lock()
            .expect("lock")
            .insert(key.to_owned());
    }

    pub(crate) fn put_calls(&self) -> usize {
        self.state.put_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn get_calls(&self) -> usize {
        self.state.get_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn copy_calls(&self) -> usize {
        self.state.copy_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn delete_calls(&self) -> usize {
        self.state.delete_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        self.state
            .objects
            .lock()
            .expect("lock")
            .keys()
            .cloned()
            .collect()
    }

    pub(crate) fn tamper(&self, doc_id: &str, sha256: &str, corrupted: Vec<u8>) {
        let key = office_asset_key(doc_id, sha256);
        let mut guard = self.state.objects.lock().expect("lock");
        if let Some(entry) = guard.get_mut(&key) {
            entry.bytes = corrupted;
        }
    }

    pub(crate) fn insert_raw(&self, key: &str, entry: FakeS3Entry) {
        self.state
            .objects
            .lock()
            .expect("lock")
            .insert(key.to_owned(), entry);
    }
}

impl Drop for FakeS3Server {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

pub(crate) fn test_scope() -> AssetDocumentScope {
    AssetDocumentScope::parse("01900000-0000-7000-8000-000000000001").expect("valid scope")
}

async fn handle_put_or_copy_object(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return (StatusCode::NOT_FOUND, "NoSuchBucket").into_response();
    }

    if let Some(copy_source) = headers
        .get("x-amz-copy-source")
        .and_then(|v| v.to_str().ok())
    {
        state.copy_calls.fetch_add(1, Ordering::SeqCst);
        let prefix = format!("{TEST_BUCKET}/");
        let Some(src_key) = copy_source.strip_prefix(&prefix) else {
            return (StatusCode::NOT_FOUND, "NoSuchKey").into_response();
        };
        let mut objects = state.objects.lock().expect("lock");
        let Some(entry) = objects.get(src_key).cloned() else {
            return (StatusCode::NOT_FOUND, "NoSuchKey").into_response();
        };
        objects.insert(key, entry);
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><CopyObjectResult><ETag>"copied"</ETag></CopyObjectResult>"#;
        return (
            StatusCode::OK,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml"),
            )],
            xml,
        )
            .into_response();
    }

    state.put_calls.fetch_add(1, Ordering::SeqCst);
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();

    state.objects.lock().expect("lock").insert(
        key,
        FakeS3Entry {
            bytes: body.to_vec(),
            content_type,
            chunked_without_length: false,
            fake_content_length: None,
        },
    );

    (
        StatusCode::OK,
        [(header::ETAG, HeaderValue::from_static("\"etag\""))],
    )
        .into_response()
}

async fn handle_get_object(
    State(state): State<Arc<FakeS3State>>,
    Path((bucket, key)): Path<(String, String)>,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return (StatusCode::NOT_FOUND, "NoSuchBucket").into_response();
    }

    state.get_calls.fetch_add(1, Ordering::SeqCst);
    let entry = state.objects.lock().expect("lock").get(&key).cloned();
    let Some(entry) = entry else {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>NoSuchKey</Code><Message>not found</Message></Error>"#;
        return (
            StatusCode::NOT_FOUND,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml"),
            )],
            xml,
        )
            .into_response();
    };

    let mut headers = HeaderMap::new();
    if let Ok(val) = HeaderValue::from_str(&entry.content_type) {
        headers.insert(header::CONTENT_TYPE, val);
    }

    if entry.chunked_without_length {
        // Stream in 4-byte chunks with no Content-Length header to test bounded streaming reads.
        let chunks: Vec<Result<Bytes, std::io::Error>> = entry
            .bytes
            .chunks(4)
            .map(|c| Ok(Bytes::copy_from_slice(c)))
            .collect();
        let stream = futures_stream_from_vec(chunks);
        return (StatusCode::OK, headers, Body::from_stream(stream)).into_response();
    }

    if let Some(fake_len) = entry.fake_content_length {
        headers.insert(
            header::CONTENT_LENGTH,
            HeaderValue::from_str(&fake_len.to_string()).expect("valid header"),
        );
    }

    (StatusCode::OK, headers, entry.bytes).into_response()
}

async fn handle_list_objects(
    State(state): State<Arc<FakeS3State>>,
    Path(bucket): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return (StatusCode::NOT_FOUND, "NoSuchBucket").into_response();
    }

    let prefix = params.get("prefix").map(String::as_str).unwrap_or("");
    let after_key = params.get("continuation-token").map(String::as_str);
    let page_size = match state.list_page_size.load(Ordering::SeqCst) {
        0 => 1000,
        n => n,
    };

    let matching: Vec<(String, usize)> = state
        .objects
        .lock()
        .expect("lock")
        .iter()
        .filter(|(k, _)| k.starts_with(prefix) && after_key.is_none_or(|token| k.as_str() > token))
        .map(|(k, v)| (k.clone(), v.bytes.len()))
        .collect();

    let slice = matching.iter().take(page_size).collect::<Vec<_>>();
    let truncated = matching.len() > slice.len();
    let next_token = slice.last().map(|(k, _)| k.as_str());

    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#,
    );
    xml.push_str(&format!("<Name>{TEST_BUCKET}</Name>"));
    xml.push_str(&format!("<Prefix>{prefix}</Prefix>"));
    xml.push_str(&format!("<IsTruncated>{truncated}</IsTruncated>"));
    if truncated && let Some(token) = next_token {
        xml.push_str(&format!(
            "<NextContinuationToken>{token}</NextContinuationToken>"
        ));
    }
    for (k, len) in slice {
        xml.push_str(&format!(
            "<Contents><Key>{k}</Key><Size>{len}</Size></Contents>"
        ));
    }
    xml.push_str("</ListBucketResult>");

    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/xml"),
        )],
        xml,
    )
        .into_response()
}

async fn handle_bulk_delete(
    State(state): State<Arc<FakeS3State>>,
    Path(bucket): Path<String>,
    body: Bytes,
) -> impl IntoResponse {
    if bucket != TEST_BUCKET {
        return (StatusCode::NOT_FOUND, "NoSuchBucket").into_response();
    }

    state.delete_calls.fetch_add(1, Ordering::SeqCst);
    let body_str = String::from_utf8_lossy(&body);
    let mut keys = Vec::new();
    let mut rest = body_str.as_ref();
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
    let fail_keys = state.fail_delete_keys.lock().expect("lock");
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><DeleteResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">"#,
    );
    for key in keys {
        if fail_keys.contains(&key) {
            xml.push_str(&format!(
                "<Error><Key>{key}</Key><Code>AccessDenied</Code><Message>simulated partial delete error</Message></Error>"
            ));
        } else {
            objects.remove(&key);
            xml.push_str(&format!("<Deleted><Key>{key}</Key></Deleted>"));
        }
    }
    xml.push_str("</DeleteResult>");

    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/xml"),
        )],
        xml,
    )
        .into_response()
}

struct VecStream<T>(std::vec::IntoIter<T>);

fn futures_stream_from_vec<T>(items: Vec<T>) -> VecStream<T> {
    VecStream(items.into_iter())
}

impl<T: Unpin> futures::Stream for VecStream<T> {
    type Item = T;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::task::Poll::Ready(self.0.next())
    }
}
