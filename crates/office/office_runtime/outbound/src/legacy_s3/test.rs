use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use office_conformance::{FakeAssetStore, check_package_invariants};
use office_runtime_core::{LegacyArchiveBytes, OfficeRuntimeError};
use opc_core::{
    ContentType, OfficeEngine, OpcPackage, PartPath, RelSource, RelType, Relationships,
};
use shared_types::document::BomPart;
use sqlx::PgPool;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use word_core::{DOCUMENT_CONTENT_TYPE, WordEngine};

use super::{ByteBudget, S3LegacyOfficeArchive, assemble_bom_zip};

#[derive(Clone)]
enum FakeS3Object {
    Fixed(Vec<u8>),
    Chunked(Vec<Vec<u8>>),
    Status(StatusCode),
}

#[derive(Default)]
struct FakeS3State {
    objects: Mutex<HashMap<String, FakeS3Object>>,
    get_calls: AtomicUsize,
}

struct FakeS3Server {
    addr: SocketAddr,
    state: Arc<FakeS3State>,
    handle: JoinHandle<()>,
}

impl FakeS3Server {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind fake S3 listener");
        let addr = listener.local_addr().expect("local addr");
        let state = Arc::new(FakeS3State::default());

        let router = Router::new()
            .route("/{bucket}/{*key}", get(handle_get_object))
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

    fn insert_fixed(&self, key: &str, bytes: Vec<u8>) {
        self.state
            .objects
            .lock()
            .expect("lock")
            .insert(key.to_owned(), FakeS3Object::Fixed(bytes));
    }

    fn insert_chunked(&self, key: &str, chunks: Vec<Vec<u8>>) {
        self.state
            .objects
            .lock()
            .expect("lock")
            .insert(key.to_owned(), FakeS3Object::Chunked(chunks));
    }

    fn insert_status(&self, key: &str, status: StatusCode) {
        self.state
            .objects
            .lock()
            .expect("lock")
            .insert(key.to_owned(), FakeS3Object::Status(status));
    }

    fn get_calls(&self) -> usize {
        self.state.get_calls.load(Ordering::SeqCst)
    }

    fn archive(&self, max_archive_bytes: usize) -> S3LegacyOfficeArchive {
        let config = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new("test", "test", None, None, "test"))
            .endpoint_url(format!("http://{}", self.addr))
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .build();
        let s3 = aws_sdk_s3::Client::from_conf(config);
        let db = PgPool::connect_lazy("postgres://localhost/unused").expect("lazy pool");
        S3LegacyOfficeArchive::new(db, s3, "test-bucket").with_max_archive_bytes(max_archive_bytes)
    }
}

impl Drop for FakeS3Server {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn handle_get_object(
    State(state): State<Arc<FakeS3State>>,
    Path((_bucket, key)): Path<(String, String)>,
) -> axum::response::Response {
    state.get_calls.fetch_add(1, Ordering::SeqCst);
    let obj = state.objects.lock().expect("lock").get(&key).cloned();
    match obj {
        Some(FakeS3Object::Fixed(bytes)) => (StatusCode::OK, bytes).into_response(),
        Some(FakeS3Object::Chunked(chunks)) => {
            let stream =
                futures::stream::iter(chunks.into_iter().map(Ok::<Vec<u8>, std::io::Error>));
            (StatusCode::OK, Body::from_stream(stream)).into_response()
        }
        Some(FakeS3Object::Status(status)) => status.into_response(),
        None => {
            let xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>NoSuchKey</Code><Key>{key}</Key></Error>"#
            );
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml"),
            );
            (StatusCode::NOT_FOUND, headers, xml).into_response()
        }
    }
}

fn minimal_docx_parts() -> Vec<(String, Vec<u8>)> {
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let doc_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:body><w:p><w:r><w:t>From BOM Parts</w:t></w:r></w:p></w:body></w:document>"#
    );
    pkg.write_part(
        doc_path.clone(),
        doc_xml.as_bytes().to_vec(),
        Some(ContentType::parse(DOCUMENT_CONTENT_TYPE).expect("valid")),
    )
    .expect("write");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &doc_path, None);
    pkg.set_rels(&pkg_rels);

    let raw_docx = pkg.save().expect("save");
    let opened = OpcPackage::open(&raw_docx).expect("open");
    opened
        .part_paths()
        .map(|p| {
            let bytes = opened.read_part(p).expect("read").into_owned();
            (p.as_str().to_owned(), bytes)
        })
        .collect()
}

#[test]
fn assembles_sorted_bom_parts_into_valid_docx_package_and_enforces_bounds() {
    let mut bom_parts = minimal_docx_parts();
    bom_parts.reverse();

    let assembled = assemble_bom_zip(&bom_parts, 1024 * 1024).expect("assemble bom zip");
    check_package_invariants(&assembled, "assembled_bom").expect("valid opc");

    let mut assets = FakeAssetStore::default();
    let loro_doc = WordEngine::new()
        .import(&assembled, &mut assets)
        .expect("import assembled docx");
    let projection = WordEngine::new().project(&loro_doc).expect("project");
    assert_eq!(projection.plain_text(), "From BOM Parts");

    // Empty parts fail closed with LegacyArchiveMissing.
    assert!(matches!(
        assemble_bom_zip(&[], 1024),
        Err(OfficeRuntimeError::LegacyArchiveMissing)
    ));

    // Oversize parts fail closed with RoomStateTooLarge.
    assert!(matches!(
        assemble_bom_zip(&bom_parts, 16),
        Err(OfficeRuntimeError::RoomStateTooLarge)
    ));

    // Traversal path fails closed with InvalidRoomState.
    let traversal = vec![("../escape.xml".to_owned(), b"<x/>".to_vec())];
    assert!(matches!(
        assemble_bom_zip(&traversal, 1024),
        Err(OfficeRuntimeError::InvalidRoomState(_))
    ));

    // Duplicate or case-colliding BOM part paths fail closed with InvalidRoomState.
    let duplicate = vec![
        ("/word/document.xml".to_owned(), b"<a/>".to_vec()),
        ("word/Document.xml".to_owned(), b"<b/>".to_vec()),
    ];
    assert!(matches!(
        assemble_bom_zip(&duplicate, 1024),
        Err(OfficeRuntimeError::InvalidRoomState(_))
    ));
}

#[tokio::test]
async fn s3_bounded_reads_enforce_content_length_chunked_cap_no_such_key_and_500() {
    let server = FakeS3Server::start().await;
    server.insert_fixed("small", b"hello-s3".to_vec());
    server.insert_fixed("oversize-fixed", vec![b'A'; 64]);
    server.insert_chunked(
        "oversize-chunked",
        vec![vec![b'B'; 20], vec![b'C'; 20], vec![b'D'; 20]],
    );
    server.insert_status("server-error", StatusCode::INTERNAL_SERVER_ERROR);

    let archive = server.archive(32);

    // Normal object within limit succeeds.
    let bytes = archive
        .read_object_with_budget("small", 32, &ByteBudget::new(32))
        .await
        .expect("small object")
        .expect("present");
    assert_eq!(bytes, b"hello-s3");

    // NoSuchKey (404 XML) maps cleanly to Ok(None).
    assert!(
        archive
            .read_object_with_budget("does-not-exist", 32, &ByteBudget::new(32))
            .await
            .expect("no such key")
            .is_none()
    );

    // HTTP 500 maps to Err(Backend).
    let err = archive
        .read_object_with_budget("server-error", 32, &ByteBudget::new(32))
        .await
        .expect_err("500 must fail");
    assert!(matches!(err, OfficeRuntimeError::Backend(_)));

    // Fixed Content-Length > max_bytes fails with RoomStateTooLarge.
    let err = archive
        .read_object_with_budget("oversize-fixed", 32, &ByteBudget::new(32))
        .await
        .expect_err("oversize fixed");
    assert!(matches!(err, OfficeRuntimeError::RoomStateTooLarge));

    // Chunked response (no Content-Length) exceeding limit mid-stream fails with RoomStateTooLarge.
    let err = archive
        .read_object_with_budget("oversize-chunked", 32, &ByteBudget::new(32))
        .await
        .expect_err("oversize chunked");
    assert!(matches!(err, OfficeRuntimeError::RoomStateTooLarge));
}

#[tokio::test]
async fn bom_downloads_enforce_shared_aggregate_budget_and_abort_on_missing_part() {
    let server = FakeS3Server::start().await;

    // 1. Happy-path multi-part BOM download produces valid DOCX.
    let parts_data = minimal_docx_parts();
    let mut bom_parts = Vec::new();
    for (idx, (path, bytes)) in parts_data.into_iter().enumerate() {
        let sha = format!("sha-{idx}");
        server.insert_fixed(&sha, bytes);
        bom_parts.push(BomPart {
            id: format!("id-{idx}"),
            sha,
            path,
        });
    }
    let archive = server.archive(1024 * 1024);
    let assembled = match archive
        .download_bom_parts(bom_parts)
        .await
        .expect("bom download")
    {
        LegacyArchiveBytes::Ready(bytes) => bytes,
        other => panic!("expected Ready archive, got {other:?}"),
    };
    check_package_invariants(&assembled, "s3_bom").expect("valid docx");

    // 2. Shared aggregate budget rejects multi-part BOM whose individual parts each fit,
    //    but whose sum exceeds max_archive_bytes.
    for i in 0..4 {
        server.insert_fixed(&format!("agg-{i}"), vec![b'X'; 30]);
    }
    let tight_archive = server.archive(80);
    let agg_parts: Vec<BomPart> = (0..4)
        .map(|i| BomPart {
            id: format!("agg-id-{i}"),
            sha: format!("agg-{i}"),
            path: format!("word/part{i}.xml"),
        })
        .collect();
    let err = tight_archive
        .download_bom_parts(agg_parts)
        .await
        .expect_err("aggregate BOM bytes exceed 80");
    assert!(matches!(err, OfficeRuntimeError::RoomStateTooLarge));

    // 3. Missing BOM part returns LegacyArchiveBytes::Missing immediately without downloading tail.
    let missing_parts: Vec<BomPart> = (0..20)
        .map(|i| BomPart {
            id: format!("miss-id-{i}"),
            sha: format!("missing-key-{i}"),
            path: format!("word/m{i:02}.xml"),
        })
        .collect();
    let calls_before = server.get_calls();
    let outcome = archive
        .download_bom_parts(missing_parts)
        .await
        .expect("missing part maps to Missing");
    assert_eq!(outcome, LegacyArchiveBytes::Missing);
    assert!(
        server.get_calls() - calls_before < 20,
        "stream should abort before fetching all 20 parts"
    );
}
