use super::*;

#[tokio::test]
async fn test_generate_upsert() {
    let document_info = DocumentMetadata {
        appearance: None,
        document_id: "AAA".to_string(),
        document_version_id: 0,
        owner: "macro|nobody@macro.com".to_string().try_into().unwrap(),
        document_name: "test_document".to_string(),
        file_type: Some("md".to_string()),
        sha: None,
        project_id: None,
        project_name: None,
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        document_bom: None,
        modification_data: None,
        created_at: None,
        updated_at: None,
        sub_type: None,
        deleted_at: None,
    };

    let markdown_result = vec![
        MarkdownParseResult {
            node_id: "node1".to_string(),
            raw_content: "# Test Header".to_string(),
            content: "Test Header".to_string(),
        },
        MarkdownParseResult {
            node_id: "node2".to_string(),
            raw_content: "This is test content.".to_string(),
            content: "This is test content.".to_string(),
        },
    ];

    let upserts = generate_upserts(document_info, markdown_result, false)
        .expect("Could not generate upserts");

    assert!(!upserts.is_empty());
    assert_eq!(upserts.len(), 2);
    assert_eq!(upserts[0].sub_type, None);
}

#[tokio::test]
async fn test_generate_upsert_with_sub_type() {
    use document_sub_type::DocumentSubType;

    let document_info = DocumentMetadata {
        appearance: None,
        document_id: "BBB".to_string(),
        document_version_id: 0,
        owner: "macro|nobody@macro.com".to_string().try_into().unwrap(),
        document_name: "test_task".to_string(),
        file_type: Some("md".to_string()),
        sha: None,
        project_id: None,
        project_name: None,
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        document_bom: None,
        modification_data: None,
        created_at: None,
        updated_at: None,
        sub_type: Some(DocumentSubType::Task),
        deleted_at: None,
    };

    let markdown_result = vec![MarkdownParseResult {
        node_id: "node1".to_string(),
        raw_content: "# Task content".to_string(),
        content: "Task content".to_string(),
    }];

    let upserts = generate_upserts(document_info, markdown_result, false)
        .expect("Could not generate upserts");

    assert_eq!(upserts.len(), 1);
    assert_eq!(upserts[0].sub_type, Some("task".to_string()));
}

fn parent_only_document_info(file_type: Option<&str>) -> DocumentMetadata {
    DocumentMetadata {
        appearance: None,
        document_id: "CCC".to_string(),
        document_version_id: 0,
        owner: "macro|nobody@macro.com".to_string().try_into().unwrap(),
        document_name: "pdf copy".to_string(),
        file_type: file_type.map(|ft| ft.to_string()),
        sha: None,
        project_id: None,
        project_name: None,
        branched_from_id: None,
        branched_from_version_id: None,
        document_family_id: None,
        document_bom: None,
        modification_data: None,
        created_at: None,
        updated_at: None,
        sub_type: None,
        deleted_at: None,
    }
}

#[test]
fn generate_upserts_preserves_a_bot_owner_principal() {
    const BOT_PRINCIPAL: &str = "bot|00000000-0000-0000-0000-00000000a1a1";

    let mut document_info = parent_only_document_info(Some("md"));
    document_info.owner = BOT_PRINCIPAL.to_string().try_into().unwrap();
    let markdown_result = vec![MarkdownParseResult {
        node_id: "node1".to_string(),
        raw_content: "# Bot document".to_string(),
        content: "Bot document".to_string(),
    }];

    let upserts = generate_upserts(document_info, markdown_result, false).expect("valid upsert");

    assert_eq!(upserts.len(), 1);
    assert_eq!(upserts[0].owner_id, BOT_PRINCIPAL);
}

#[test]
fn test_generate_parent_only_upsert() {
    let args = generate_parent_only_upsert(parent_only_document_info(Some("zip")), false)
        .expect("could not generate parent-only upsert")
        .expect("expected upsert args");

    assert_eq!(args.document_id, "CCC");
    assert_eq!(args.document_name, "pdf copy");
    assert_eq!(args.owner_id, "macro|nobody@macro.com");
    assert_eq!(args.file_type, "zip");
    assert_eq!(args.sub_type, None);
    assert_eq!(args.node_id, "");
    assert_eq!(args.content, "");
    assert_eq!(args.raw_content, None);
    assert!(args.properties.is_empty());
    assert!(!args.is_email_attachment);
}

#[test]
fn a_parent_only_upsert_carries_the_email_attachment_flag() {
    let args = generate_parent_only_upsert(parent_only_document_info(Some("zip")), true)
        .expect("could not generate parent-only upsert")
        .expect("expected upsert args");

    assert!(args.is_email_attachment);
}

#[test]
fn every_markdown_chunk_carries_the_email_attachment_flag() {
    let markdown_result = vec![
        MarkdownParseResult {
            node_id: "node1".to_string(),
            raw_content: "# Forwarded".to_string(),
            content: "Forwarded".to_string(),
        },
        MarkdownParseResult {
            node_id: "node2".to_string(),
            raw_content: "Body".to_string(),
            content: "Body".to_string(),
        },
    ];

    let upserts = generate_upserts(parent_only_document_info(Some("md")), markdown_result, true)
        .expect("valid upserts");

    assert_eq!(upserts.len(), 2);
    assert!(upserts.iter().all(|upsert| upsert.is_email_attachment));
}

#[test]
fn test_canvas_routes_to_parent_only_indexing() {
    assert!(should_index_parent_only(&FileType::Canvas));
}

#[test]
fn test_generate_canvas_parent_only_upsert_has_no_content_chunk() {
    let args = generate_parent_only_upsert(parent_only_document_info(Some("canvas")), false)
        .expect("could not generate parent-only upsert")
        .expect("expected upsert args");

    assert_eq!(args.document_id, "CCC");
    assert_eq!(args.document_name, "pdf copy");
    assert_eq!(args.owner_id, "macro|nobody@macro.com");
    assert_eq!(args.file_type, "canvas");
    assert_eq!(args.node_id, "");
    assert_eq!(args.content, "");
    assert_eq!(args.raw_content, None);
    assert!(args.properties.is_empty());
}

#[test]
fn test_generate_parent_only_upsert_without_file_type() {
    let args = generate_parent_only_upsert(parent_only_document_info(None), false)
        .expect("could not generate parent-only upsert");

    assert!(args.is_none());
}

#[test]
fn test_design_content_is_indexed_but_other_vector_files_are_name_only() {
    for design in [FileType::Fig, FileType::Psd, FileType::Psb, FileType::Ai] {
        assert!(!should_index_parent_only(&design), "{design}");
    }
    assert!(should_index_parent_only(&FileType::Eps));
    assert!(should_index_parent_only(&FileType::Dwg));
}

#[test]
fn raw_document_key_is_under_the_stored_owner() {
    let owner: Owner = "macro|owner@macro.com".to_string().try_into().unwrap();
    let message = |user_id: &str, version: Option<&str>| SearchExtractorMessage {
        user_id: user_id.to_string(),
        document_id: "DDD".to_string(),
        file_type: FileType::Md,
        document_version_id: version.map(str::to_string),
        index_override: None,
    };
    let latest = build_cloud_storage_bucket_document_key(&owner, "DDD", "7");
    let converted = build_docx_to_pdf_converted_document_key(&owner, "DDD");

    let check = |message: SearchExtractorMessage, version: &str, expected: Option<&str>| {
        assert_eq!(
            raw_document_key(&owner, &message, version).as_deref(),
            expected,
            "{message:?} at version {version}"
        );
    };

    check(message("", None), "7", Some(&latest));
    check(message("", Some("7")), "7", Some(&latest));
    check(
        message("macro|other@macro.com", Some("7")),
        "7",
        Some(&latest),
    );
    check(message("", Some("6")), "7", None);
    check(
        message("", Some(CONVERTED_DOCUMENT_FILE_NAME)),
        CONVERTED_DOCUMENT_FILE_NAME,
        Some(&converted),
    );
}

/// The document in `basic_versioned_document`: a PDF uploaded as version 1
/// and saved again as version 2, so it is served from version 1.
const SAVED_PDF: &str = "document-one";
const BUCKET: &str = "document-storage";

fn saved_pdf_message(file_type: FileType, version: &str) -> SearchExtractorMessage {
    SearchExtractorMessage {
        user_id: "macro|user@user.com".to_string(),
        document_id: SAVED_PDF.to_string(),
        file_type,
        document_version_id: Some(version.to_string()),
        index_override: None,
    }
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_pdf_is_indexed_from_the_version_it_is_served_from(pool: sqlx::PgPool) {
    let owner: Owner = "macro|user@user.com".to_string().try_into().unwrap();
    let served = build_cloud_storage_bucket_document_key(&owner, SAVED_PDF, 1);
    let latest = build_cloud_storage_bucket_document_key(&owner, SAVED_PDF, 2);
    let converted = build_docx_to_pdf_converted_document_key(&owner, SAVED_PDF);

    for (file_type, version, expected) in [
        (FileType::Pdf, "1", Some(&served)),
        (FileType::Pdf, "2", None),
        (
            FileType::Pdf,
            CONVERTED_DOCUMENT_FILE_NAME,
            Some(&converted),
        ),
        (
            FileType::Docx,
            CONVERTED_DOCUMENT_FILE_NAME,
            Some(&converted),
        ),
        (FileType::Md, "1", None),
        (FileType::Md, "2", Some(&latest)),
    ] {
        let message = saved_pdf_message(file_type, version);
        let indexed = indexed_version_id(&pool, &message, 2).await.unwrap();
        assert_eq!(
            raw_document_key(&owner, &message, &indexed).as_ref(),
            expected,
            "{file_type} at version {version}"
        );
    }
}

type Requests = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

/// Stands in for both S3 and OpenSearch: every object read returns `object`,
/// and each request is recorded as `METHOD path` with its body. The index holds
/// a parent for every document it is asked about.
async fn fake_storage(object: &'static [u8]) -> (String, Requests) {
    fake_storage_holding(Stored::File(object), Parents::All).await
}

/// What a fake bucket answers every object read with.
#[derive(Clone, Copy)]
enum Stored {
    /// This object.
    File(&'static [u8]),
    /// `NoSuchKey`: the bucket holds no such object.
    Missing,
    /// This S3 error, which is not the object's absence.
    Failing(u16, &'static str),
}

/// An S3 error response with `code`.
fn s3_error(status: u16, code: &str) -> axum::response::Response {
    use axum::response::IntoResponse;

    (
        axum::http::StatusCode::from_u16(status).unwrap(),
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Error><Code>{code}</Code><Message>{code}</Message></Error>"
        ),
    )
        .into_response()
}

/// Which parents a fake documents index holds.
#[derive(Clone, Copy)]
enum Parents {
    /// One for every document it is asked about.
    All,
    /// None.
    #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
    None,
    /// It cannot say: every search fails.
    Unreadable,
}

/// [`fake_storage`], with a bucket that answers with `stored` and an index
/// that holds `parents`.
async fn fake_storage_holding(stored: Stored, parents: Parents) -> (String, Requests) {
    use axum::{
        Json,
        body::Bytes,
        http::{HeaderMap, Method, StatusCode, Uri},
        response::IntoResponse,
    };

    let requests = Requests::default();
    let recorded = requests.clone();
    let app = axum::Router::new().fallback(
        move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
            let recorded = recorded.clone();
            async move {
                // Any process on the machine can connect to a loopback port, and
                // a dev host can hand this server a port another tool is polling
                // for readiness. Only requests from the clients under test count.
                if !sent_by_test_client(&headers) {
                    return StatusCode::NOT_FOUND.into_response();
                }
                let path = uri.path().to_string();
                recorded.lock().unwrap().push((
                    format!("{method} {path}"),
                    String::from_utf8_lossy(&body).into_owned(),
                ));
                if method == Method::GET {
                    match stored {
                        Stored::File(object) => object.into_response(),
                        Stored::Missing => s3_error(404, "NoSuchKey"),
                        Stored::Failing(status, code) => s3_error(status, code),
                    }
                } else if path.ends_with("/_search") {
                    let asked: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let hits: Vec<serde_json::Value> = match parents {
                        Parents::All => asked["query"]["bool"]["filter"][0]["ids"]["values"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|id| serde_json::json!({ "_id": id }))
                            .collect(),
                        #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
                        Parents::None => Vec::new(),
                        Parents::Unreadable => {
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        }
                    };
                    Json(serde_json::json!({
                        "timed_out": false,
                        "_shards": { "total": 1, "successful": 1, "failed": 0 },
                        "hits": { "hits": hits },
                    }))
                    .into_response()
                } else if path.ends_with("/_delete_by_query") {
                    Json(serde_json::json!({ "deleted": 1 })).into_response()
                } else if path.ends_with("/_bulk") {
                    Json(serde_json::json!({
                        "errors": false,
                        "items": [{ "index": { "status": 201 } }],
                    }))
                    .into_response()
                } else {
                    StatusCode::NOT_FOUND.into_response()
                }
            }
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (endpoint, requests)
}

/// Whether a request came from the OpenSearch or S3 client a test drives.
fn sent_by_test_client(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|agent| agent.to_str().ok())
        .is_some_and(|agent| {
            agent.starts_with("opensearch-rs/") || agent.starts_with("aws-sdk-rust/")
        })
}

#[tokio::test]
async fn a_request_from_another_process_is_not_recorded() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let (endpoint, requests) = fake_storage(b"object").await;
    let address = endpoint.trim_start_matches("http://");
    let mut probe = tokio::net::TcpStream::connect(address).await.unwrap();
    probe
        .write_all(
            format!(
                "GET / HTTP/1.1\r\nHost: {address}\r\nUser-Agent: Go-http-client/1.1\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = String::new();
    probe.read_to_string(&mut response).await.unwrap();

    assert!(response.starts_with("HTTP/1.1 404"), "{response}");
    assert_eq!(*requests.lock().unwrap(), Vec::new());
}

fn fake_s3(endpoint: &str) -> s3_client::S3 {
    use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};

    s3_client::S3::new(aws_sdk_s3::Client::from_conf(
        aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new("test", "test", None, None, "test"))
            .endpoint_url(endpoint)
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .build(),
    ))
}

fn fake_opensearch(endpoint: &str) -> OpensearchClient {
    OpensearchClient::new(endpoint.to_string(), String::new(), String::new()).unwrap()
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_message_for_a_version_the_pdf_is_not_served_from_changes_nothing(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"not a pdf").await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &saved_pdf_message(FileType::Pdf, "2"),
    )
    .await
    .unwrap();

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(lines, ["POST /documents/_search"]);
}

/// A PDF whose first index never landed gets no later chance from its own
/// version, so its new version indexes the version it is served from.
#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_new_version_of_a_pdf_missing_from_the_index_indexes_its_served_version(
    pool: sqlx::PgPool,
) {
    let (endpoint, requests) =
        fake_storage_holding(Stored::File(b"not a pdf"), Parents::None).await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &saved_pdf_message(FileType::Pdf, "2"),
    )
    .await
    .unwrap();

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[0], "POST /documents/_search");
    assert!(
        lines[1].starts_with(&format!("GET /{BUCKET}/")) && lines[1].ends_with("/document-one/1"),
        "{lines:?}"
    );
    assert_eq!(lines[3], "POST /documents/_bulk");
}

/// A repair that cannot tell whether the PDF is indexed leaves it to the
/// backfill: the version event itself changes nothing, so it does not fail.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_new_pdf_version_whose_index_cannot_answer_still_succeeds(pool: sqlx::PgPool) {
    let (endpoint, requests) =
        fake_storage_holding(Stored::File(b"not a pdf"), Parents::Unreadable).await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &saved_pdf_message(FileType::Pdf, "2"),
    )
    .await
    .expect("a failed repair is not the event's failure");

    let requests = requests.lock().unwrap().clone();
    assert!(
        requests
            .iter()
            .all(|(line, _)| line == "POST /documents/_search"),
        "{requests:?}"
    );
}

#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn an_unreadable_pdf_is_indexed_by_name_only(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"not a pdf").await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &saved_pdf_message(FileType::Pdf, "1"),
    )
    .await
    .expect("an unreadable pdf is not an error to retry");

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("GET /{BUCKET}/")) && lines[0].ends_with("/document-one/1"),
        "{lines:?}"
    );
    assert_eq!(lines[1], "POST /documents/_delete_by_query");
    assert_eq!(lines[2], "POST /documents/_bulk");
    let bulk: Vec<serde_json::Value> = requests[2]
        .1
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(bulk.len(), 2, "only the parent doc is written: {bulk:?}");
    assert_eq!(bulk[1]["document_name"], "test_document_name");
    assert_eq!(bulk[1]["document_relation"], "document");
}

/// Indexes a `text_documents` fixture document whose stored content is
/// `object`, and returns the storage and search requests made, with each
/// `_bulk` body parsed into its lines.
async fn index_text_file(
    pool: &sqlx::PgPool,
    document_id: &str,
    file_type: FileType,
    object: &'static [u8],
) -> (Vec<String>, Vec<serde_json::Value>) {
    let (endpoint, requests) = fake_storage(object).await;
    let message = SearchExtractorMessage {
        user_id: String::new(),
        document_id: document_id.to_string(),
        file_type,
        document_version_id: None,
        index_override: None,
    };

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &message,
    )
    .await
    .expect("a text file is indexed without an error to retry");

    let requests = requests.lock().unwrap().clone();
    let lines = requests.iter().map(|(line, _)| line.clone()).collect();
    let bulk = requests
        .iter()
        .filter(|(line, _)| line.ends_with("/_bulk"))
        .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
        .collect();
    (lines, bulk)
}

fn indexed_content(bulk: &[serde_json::Value]) -> Vec<&str> {
    bulk.iter()
        .filter_map(|line| line["content"].as_str())
        .filter(|content| !content.is_empty())
        .collect()
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn html_in_a_legacy_charset_is_indexed_by_its_text(pool: sqlx::PgPool) {
    let (lines, bulk) = index_text_file(
        &pool,
        "htm-document",
        FileType::Htm,
        b"<meta charset=windows-1252><p>Caf\xe9 \x93menu\x94</p>",
    )
    .await;

    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("GET /{BUCKET}/")),
        "{lines:?}"
    );
    assert_eq!(lines[1], "POST /documents/_bulk");
    assert_eq!(lines[2], "POST /documents/_delete_by_query");
    assert_eq!(
        indexed_content(&bulk),
        ["<meta charset=windows-1252><p>Café \u{201c}menu\u{201d}</p>"]
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn html_with_invalid_utf8_is_indexed_instead_of_failing(pool: sqlx::PgPool) {
    let (lines, bulk) = index_text_file(
        &pool,
        "htm-document",
        FileType::Htm,
        b"<html><title>Quarterly report\x92s summary</title></html>",
    )
    .await;

    assert_eq!(
        lines[1..],
        ["POST /documents/_bulk", "POST /documents/_delete_by_query"],
        "{lines:?}"
    );
    assert_eq!(
        indexed_content(&bulk),
        ["<html><title>Quarterly report\u{fffd}s summary</title></html>"]
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn valid_utf8_html_is_indexed_unchanged(pool: sqlx::PgPool) {
    let html = "<meta charset=\"utf-8\"><p>naïve café — 東京</p>";

    let (lines, bulk) =
        index_text_file(&pool, "html-document", FileType::Html, html.as_bytes()).await;

    assert_eq!(
        lines[1..],
        ["POST /documents/_bulk", "POST /documents/_delete_by_query"],
        "{lines:?}"
    );
    assert_eq!(indexed_content(&bulk), [html]);
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_binary_file_named_as_html_is_indexed_by_name_only(pool: sqlx::PgPool) {
    let (lines, bulk) = index_text_file(
        &pool,
        "htm-document",
        FileType::Htm,
        b"\x1f\x8b\x08\x00\xd4\xe1\xfa\xff\x80\x81\xfe\xb0\xc0\xf5",
    )
    .await;

    assert_eq!(
        lines[1..],
        ["POST /documents/_delete_by_query", "POST /documents/_bulk"],
        "{lines:?}"
    );
    assert_eq!(bulk.len(), 2, "only the parent doc is written: {bulk:?}");
    assert_eq!(bulk[1]["document_name"], "saved page");
    assert!(indexed_content(&bulk).is_empty(), "{bulk:?}");
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn legacy_markdown_with_invalid_utf8_is_indexed(pool: sqlx::PgPool) {
    let (lines, bulk) = index_text_file(
        &pool,
        "md-document",
        FileType::Md,
        b"{\"root\":{\"children\":[{\"$\":{\"id\":\"n1\",\"searchText\":\"Caf\xe9 notes\"}}]}}",
    )
    .await;

    assert_eq!(
        lines[1..],
        ["POST /documents/_bulk", "POST /documents/_delete_by_query"],
        "{lines:?}"
    );
    assert_eq!(indexed_content(&bulk), ["Caf\u{fffd} notes"]);
}

/// The parent doc among the lines of a `_bulk` body.
fn indexed_parent(bulk: &[serde_json::Value]) -> &serde_json::Value {
    bulk.iter()
        .find(|line| line["document_relation"] == "document")
        .expect("a parent doc is written")
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("email_attachment_documents"))
)]
async fn a_full_index_marks_only_email_attachments(pool: sqlx::PgPool) {
    let (_, attachment) =
        index_text_file(&pool, "attachment-a", FileType::Html, b"<p>forwarded</p>").await;
    let (_, own) = index_text_file(&pool, "plain-d", FileType::Html, b"<p>mine</p>").await;

    assert_eq!(indexed_parent(&attachment)["is_email_attachment"], true);
    assert_eq!(indexed_parent(&own)["is_email_attachment"], false);
}

#[tokio::test]
async fn test_unreadable_designs_are_read_errors() {
    for file_type in [FileType::Psd, FileType::Psb, FileType::Ai, FileType::Md] {
        let read = read_design_text(file_type, b"not a design".to_vec()).await;
        assert!(read.is_err(), "{file_type}");
    }
}

const LEXICAL_TEST_KEY: &str = "search-processing-test";

/// Stands in for the lexical service: answers every request from the test's
/// client with `status` and `body`, and counts them.
async fn fake_lexical(
    status: axum::http::StatusCode,
    body: &'static str,
) -> (lexical_client::LexicalClient, Requests) {
    use axum::{
        http::{HeaderMap, Method, Uri},
        response::IntoResponse,
    };

    let requests = Requests::default();
    let recorded = requests.clone();
    let app = axum::Router::new().fallback(move |method: Method, uri: Uri, headers: HeaderMap| {
        let recorded = recorded.clone();
        async move {
            if headers
                .get("x-internal-auth-key")
                .and_then(|key| key.to_str().ok())
                != Some(LEXICAL_TEST_KEY)
            {
                return axum::http::StatusCode::UNAUTHORIZED.into_response();
            }
            recorded
                .lock()
                .unwrap()
                .push((format!("{method} {}", uri.path()), String::new()));
            (status, body).into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        lexical_client::LexicalClient::new(LEXICAL_TEST_KEY.to_owned(), endpoint),
        requests,
    )
}

fn md_message() -> SearchExtractorMessage {
    SearchExtractorMessage {
        user_id: String::new(),
        document_id: "md-document".to_string(),
        file_type: FileType::Md,
        document_version_id: None,
        index_override: None,
    }
}

const STORED_MARKDOWN: &[u8] =
    b"{\"root\":{\"children\":[{\"$\":{\"id\":\"n1\",\"searchText\":\"older notes\"}}]}}";

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_document_the_parser_fails_on_is_not_indexed_from_stored_content(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(STORED_MARKDOWN).await;
    let (lexical, parses) = fake_lexical(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        r#"{"error":true,"message":"Internal server error"}"#,
    )
    .await;

    let result = update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await;

    assert!(result.is_err(), "a failed parse is an error to retry");
    assert_eq!(
        parses
            .lock()
            .unwrap()
            .iter()
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>(),
        ["GET /search/md-document"]
    );
    assert_eq!(
        *requests.lock().unwrap(),
        Vec::new(),
        "neither the stored content nor the index is touched"
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_document_the_sync_service_does_not_hold_is_indexed_from_stored_content(
    pool: sqlx::PgPool,
) {
    let (endpoint, requests) = fake_storage(STORED_MARKDOWN).await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::NOT_FOUND,
        r#"{"error":true,"message":"Document not found"}"#,
    )
    .await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await
    .expect("the stored content is the document's latest");

    let requests = requests.lock().unwrap().clone();
    let bulk: Vec<serde_json::Value> = requests
        .iter()
        .filter(|(line, _)| line.ends_with("/_bulk"))
        .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
        .collect();
    assert_eq!(indexed_content(&bulk), ["older notes"]);
}

/// Stored content with no text writes no chunk, so the document is indexed by
/// name only: it stays findable, and an edit finds its parent.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn stored_content_without_text_is_indexed_by_name_only(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"{\"root\":{\"children\":[]}}").await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::NOT_FOUND,
        r#"{"error":true,"message":"Document not found"}"#,
    )
    .await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await
    .expect("a document with no text is indexed by name");

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(
        lines[1..],
        ["POST /documents/_delete_by_query", "POST /documents/_bulk"],
        "{lines:?}"
    );
    let bulk: Vec<serde_json::Value> = requests
        .iter()
        .filter(|(line, _)| line.ends_with("/_bulk"))
        .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
        .collect();
    assert_eq!(bulk.len(), 2, "{bulk:?}");
    assert_eq!(bulk[0]["index"]["_id"], "md-document");
    assert_eq!(bulk[1]["document_relation"], "document");
    assert_eq!(bulk[1]["document_name"], "notes");
}

/// An empty stored file writes only the name-only parent and deletes no
/// chunk: a document edited in the app keeps its body in the sync service, so
/// an empty file does not mean the body is empty.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn an_empty_stored_file_is_indexed_by_name_and_keeps_its_chunks(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"").await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::NOT_FOUND,
        r#"{"error":true,"message":"Document not found"}"#,
    )
    .await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await
    .expect("an empty document is indexed by name");

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(lines[1..], ["POST /documents/_bulk"], "{lines:?}");
    let bulk: Vec<serde_json::Value> = requests[1]
        .1
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(bulk.len(), 2, "{bulk:?}");
    assert_eq!(bulk[1]["document_relation"], "document");
    assert_eq!(bulk[1]["document_name"], "notes");
}

/// A document the sync service holds no copy of and whose stored file is gone
/// is indexed by name and keeps its chunks.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_document_neither_the_sync_service_nor_storage_holds_is_indexed_by_name(
    pool: sqlx::PgPool,
) {
    let (endpoint, requests) = fake_storage_holding(Stored::Missing, Parents::All).await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::NOT_FOUND,
        r#"{"error":true,"message":"Document not found"}"#,
    )
    .await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await
    .expect("a document whose file is gone is indexed by name");

    let requests = requests.lock().unwrap().clone();
    let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
    assert!(
        lines[0].starts_with(&format!("GET /{BUCKET}/")),
        "{lines:?}"
    );
    assert_eq!(lines[1..], ["POST /documents/_bulk"], "{lines:?}");
    let bulk: Vec<serde_json::Value> = requests[1]
        .1
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(bulk.len(), 2, "{bulk:?}");
    assert_eq!(bulk[1]["document_relation"], "document");
    assert_eq!(bulk[1]["document_name"], "notes");
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_404_that_is_not_lexicals_answer_is_not_indexed_from_stored_content(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(STORED_MARKDOWN).await;
    let (lexical, _) = fake_lexical(axum::http::StatusCode::NOT_FOUND, "404 page not found").await;

    let result = update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &md_message(),
    )
    .await;

    assert!(
        result.is_err(),
        "a route or gateway 404 is an error to retry"
    );
    assert_eq!(*requests.lock().unwrap(), Vec::new());
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_rebuild_indexes_a_document_the_parser_fails_on_from_stored_content(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(STORED_MARKDOWN).await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        r#"{"error":true,"message":"Internal server error"}"#,
    )
    .await;
    let message = SearchExtractorMessage {
        index_override: Some("documents_rebuild".to_string()),
        ..md_message()
    };

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &message,
    )
    .await
    .expect("a rebuild keeps the document");

    let requests = requests.lock().unwrap().clone();
    let bulk: Vec<serde_json::Value> = requests
        .iter()
        .filter(|(line, _)| line == "POST /documents_rebuild/_bulk")
        .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
        .collect();
    assert_eq!(indexed_content(&bulk), ["older notes"], "{requests:?}");
}

/// A rebuild reads the stored file only in place of a parse that failed, so
/// when that file is gone the parse is retried instead of the document being
/// written into the rebuild by name.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_rebuild_retries_a_failed_parse_whose_stored_file_is_gone(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage_holding(Stored::Missing, Parents::All).await;
    let (lexical, _) = fake_lexical(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        r#"{"error":true,"message":"Internal server error"}"#,
    )
    .await;
    let message = SearchExtractorMessage {
        index_override: Some("documents_rebuild".to_string()),
        ..md_message()
    };

    let result = update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &no_live_word(),
        &message,
    )
    .await;

    let error = result.expect_err("the failed parse is retried");
    assert!(
        format!("{error:#}").contains("failed to parse markdown with lexical"),
        "{error:#}"
    );
    let requests = requests.lock().unwrap().clone();
    assert!(
        !requests.iter().any(|(line, _)| line.ends_with("/_bulk")),
        "nothing is written into the rebuild: {requests:?}"
    );
}

/// The ids a stale-chunk delete keeps, and the document it is limited to.
fn kept_by_delete(body: &str) -> (String, Vec<String>) {
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    let query = &body["query"]["bool"];
    let document = query["filter"][0]["term"]["entity_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut kept: Vec<String> = query["must_not"][0]["ids"]["values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect();
    kept.sort();
    (document, kept)
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(path = "../../../../fixtures", scripts("text_documents"))
)]
async fn a_reindexed_text_file_deletes_every_chunk_but_the_one_it_wrote(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"<p>menu</p>").await;
    let message = SearchExtractorMessage {
        user_id: String::new(),
        document_id: "html-document".to_string(),
        file_type: FileType::Html,
        document_version_id: None,
        index_override: None,
    };

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &no_live_word(),
        &message,
    )
    .await
    .unwrap();

    let requests = requests.lock().unwrap().clone();
    let written: Vec<String> = requests
        .iter()
        .filter(|(line, _)| line == "POST /documents/_bulk")
        .flat_map(|(_, body)| {
            body.lines()
                .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        })
        .filter_map(|line| line["index"]["_id"].as_str().map(str::to_owned))
        .collect();
    let delete = requests
        .iter()
        .find(|(line, _)| line == "POST /documents/_delete_by_query")
        .expect("the previous chunks are deleted");
    let mut written = written;
    written.sort();
    assert_eq!(written.len(), 2, "the parent and one chunk: {written:?}");
    assert_eq!(
        kept_by_delete(&delete.1),
        ("html-document".to_owned(), written)
    );
}

#[tokio::test]
async fn a_shorter_pdf_deletes_the_pages_it_no_longer_has() {
    let (endpoint, requests) = fake_storage(b"").await;
    let message = SearchExtractorMessage {
        user_id: String::new(),
        document_id: "CCC".to_string(),
        file_type: FileType::Pdf,
        document_version_id: None,
        index_override: None,
    };
    let pages = ["1", "2"].map(|page| MarkdownParseResult {
        node_id: page.to_string(),
        raw_content: format!("page {page}"),
        content: format!("page {page}"),
    });
    let upserts = generate_upserts(
        parent_only_document_info(Some("pdf")),
        pages.to_vec(),
        false,
    )
    .unwrap();

    upsert_document(&fake_opensearch(&endpoint), &message, upserts)
        .await
        .unwrap();

    let requests = requests.lock().unwrap().clone();
    assert_eq!(
        requests
            .iter()
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>(),
        ["POST /documents/_bulk", "POST /documents/_delete_by_query"]
    );
    assert_eq!(
        kept_by_delete(&requests[1].1),
        (
            "CCC".to_owned(),
            vec!["CCC".to_owned(), "CCC:1".to_owned(), "CCC:2".to_owned()]
        ),
        "pages past the second, left by a longer version, are deleted"
    );
}

/// Document storage when no live Word copy is asked for: any call fails.
fn no_live_word() -> LiveWordReader {
    LiveWordReader::new("http://127.0.0.1:9".to_owned(), "test-key".to_owned()).unwrap()
}

/// Document storage answering the live Word read with `status` and `body`,
/// recording each request path with the internal key it carried.
async fn fake_live_word(
    status: axum::http::StatusCode,
    body: &'static str,
) -> (LiveWordReader, Requests) {
    use axum::{
        http::{HeaderMap, Uri},
        response::IntoResponse,
    };

    let requests = Requests::default();
    let recorded = requests.clone();
    let app = axum::Router::new().fallback(move |uri: Uri, headers: HeaderMap| {
        let recorded = recorded.clone();
        async move {
            // Only the reader under test counts (see `sent_by_test_client`).
            let from_reader = headers
                .get(axum::http::header::USER_AGENT)
                .is_some_and(|agent| agent == "search_processing_service");
            if !from_reader {
                return axum::http::StatusCode::NOT_FOUND.into_response();
            }
            let key = headers
                .get("x-internal-auth-key")
                .and_then(|key| key.to_str().ok())
                .unwrap_or_default()
                .to_owned();
            recorded.lock().unwrap().push((uri.path().to_owned(), key));
            (
                status,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        LiveWordReader::new(endpoint, "test-key".to_owned()).unwrap(),
        requests,
    )
}

const LIVE_BLOCKS: &str = r#"{"blocks":[
    {"id":"1","text":"MUTUAL NON-DISCLOSURE AGREEMENT, edited in Macro"},
    {"id":"2","text":""},
    {"id":"7","text":"Each party keeps the other's information confidential."}
]}"#;

#[test]
fn a_word_hit_points_at_a_page_or_a_block() {
    #[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
    assert_eq!(DocxNodeId::Page(3).to_string(), "3");
    assert_eq!(DocxNodeId::Block("12".to_owned()).to_string(), "block:12");
}

#[test]
fn live_paragraphs_chunk_in_order_from_their_first_block() {
    let long = "x".repeat(LIVE_WORD_CHUNK_CHARS);
    let blocks = LiveWordBlocks {
        blocks: vec![
            documents_core::word_blocks::LiveWordBlock {
                id: "1".to_owned(),
                text: "Title".to_owned(),
            },
            documents_core::word_blocks::LiveWordBlock {
                id: "2".to_owned(),
                text: " ".to_owned(),
            },
            documents_core::word_blocks::LiveWordBlock {
                id: "3".to_owned(),
                text: long.clone(),
            },
            documents_core::word_blocks::LiveWordBlock {
                id: "4".to_owned(),
                text: "After a full chunk".to_owned(),
            },
        ],
    };

    assert_eq!(
        live_word_chunks(&blocks),
        vec![
            (DocxNodeId::Block("1".to_owned()), format!("Title\n{long}")),
            (
                DocxNodeId::Block("4".to_owned()),
                "After a full chunk".to_owned()
            ),
        ]
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_word_room_change_indexes_the_live_paragraphs_by_block(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"converted pdf, never read").await;
    let (live_word, reads) = fake_live_word(axum::http::StatusCode::OK, LIVE_BLOCKS).await;
    let (lexical, _) = fake_lexical(axum::http::StatusCode::NOT_FOUND, "{}").await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &live_word,
        &saved_pdf_message(FileType::Docx, "1"),
    )
    .await
    .unwrap();

    assert_eq!(
        *reads.lock().unwrap(),
        [(
            format!("/internal/documents/{SAVED_PDF}/live-word-blocks"),
            "test-key".to_owned()
        )]
    );
    let requests = requests.lock().unwrap().clone();
    assert!(
        !requests.iter().any(|(line, _)| line.starts_with("GET ")),
        "the converted PDF is not read: {requests:?}"
    );
    let bulk: Vec<serde_json::Value> = requests
        .iter()
        .filter(|(line, _)| line.ends_with("/_bulk"))
        .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
        .collect();
    let chunks: Vec<(&str, &str)> = bulk
        .iter()
        .filter_map(|line| Some((line["node_id"].as_str()?, line["content"].as_str()?)))
        .filter(|(_, content)| !content.is_empty())
        .collect();
    assert_eq!(
        chunks,
        [(
            "block:1",
            "MUTUAL NON-DISCLOSURE AGREEMENT, edited in Macro\nEach party keeps the other's information confidential."
        )]
    );
    assert!(
        requests
            .iter()
            .any(|(line, _)| line.ends_with("/_delete_by_query")),
        "the page chunks it replaces are deleted"
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_word_room_change_without_a_live_copy_leaves_the_index_alone(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"converted pdf").await;
    let (live_word, reads) = fake_live_word(axum::http::StatusCode::NOT_FOUND, "{}").await;
    let (lexical, _) = fake_lexical(axum::http::StatusCode::NOT_FOUND, "{}").await;

    update_search_with_sync_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &lexical,
        &live_word,
        &saved_pdf_message(FileType::Docx, "1"),
    )
    .await
    .unwrap();

    assert_eq!(reads.lock().unwrap().len(), 1);
    assert_eq!(*requests.lock().unwrap(), Vec::new());
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_late_conversion_of_a_word_document_with_a_live_copy_indexes_the_live_copy(
    pool: sqlx::PgPool,
) {
    let (endpoint, requests) = fake_storage(b"converted pdf, never read").await;
    let (live_word, _) = fake_live_word(axum::http::StatusCode::OK, LIVE_BLOCKS).await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &live_word,
        &saved_pdf_message(FileType::Docx, CONVERTED_DOCUMENT_FILE_NAME),
    )
    .await
    .unwrap();

    let requests = requests.lock().unwrap().clone();
    assert!(!requests.iter().any(|(line, _)| line.starts_with("GET ")));
    assert!(
        requests
            .iter()
            .any(|(_, body)| body.contains("\"node_id\":\"block:1\"")),
        "{requests:?}"
    );
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_conversion_of_a_word_document_without_a_live_copy_indexes_its_pdf(pool: sqlx::PgPool) {
    let (endpoint, requests) = fake_storage(b"not a pdf").await;
    let (live_word, reads) = fake_live_word(axum::http::StatusCode::NOT_FOUND, "{}").await;

    update_search_with_raw_document(
        &fake_opensearch(&endpoint),
        &pool,
        &fake_s3(&endpoint),
        BUCKET,
        &live_word,
        &saved_pdf_message(FileType::Docx, CONVERTED_DOCUMENT_FILE_NAME),
    )
    .await
    .unwrap();

    assert_eq!(reads.lock().unwrap().len(), 1);
    let requests = requests.lock().unwrap().clone();
    assert!(
        requests.iter().any(|(line, _)| line.starts_with("GET ")),
        "the converted PDF is read: {requests:?}"
    );
}

/// A document whose stored file is gone (a Word document whose conversion
/// never wrote its PDF) is indexed by name, as the app lists it, and keeps its
/// chunks.
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_document_whose_stored_file_is_gone_is_indexed_by_name(pool: sqlx::PgPool) {
    for (file_type, version, file) in [
        (FileType::Pdf, "1", "/document-one/1"),
        (
            FileType::Docx,
            CONVERTED_DOCUMENT_FILE_NAME,
            "/document-one/converted.pdf",
        ),
    ] {
        let (endpoint, requests) = fake_storage_holding(Stored::Missing, Parents::All).await;
        let (live_word, _) = fake_live_word(axum::http::StatusCode::NOT_FOUND, "{}").await;

        update_search_with_raw_document(
            &fake_opensearch(&endpoint),
            &pool,
            &fake_s3(&endpoint),
            BUCKET,
            &live_word,
            &saved_pdf_message(file_type, version),
        )
        .await
        .expect("a missing file is not an error to retry");

        let requests = requests.lock().unwrap().clone();
        let lines: Vec<&str> = requests.iter().map(|(line, _)| line.as_str()).collect();
        assert_eq!(lines.len(), 2, "{file_type}: {lines:?}");
        assert!(
            lines[0].starts_with(&format!("GET /{BUCKET}/")) && lines[0].ends_with(file),
            "{file_type}: {lines:?}"
        );
        assert_eq!(lines[1], "POST /documents/_bulk", "{file_type}: {lines:?}");
        let bulk: Vec<serde_json::Value> = requests[1]
            .1
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(bulk.len(), 2, "{file_type}: only the parent is written");
        assert_eq!(bulk[1]["document_name"], "test_document_name");
        assert_eq!(bulk[1]["document_relation"], "document");
    }
}

#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_stored_file_storage_cannot_read_is_an_error_to_retry(pool: sqlx::PgPool) {
    for (status, code) in [
        (403, "AccessDenied"),
        (404, "NoSuchBucket"),
        (503, "SlowDown"),
    ] {
        let (endpoint, requests) =
            fake_storage_holding(Stored::Failing(status, code), Parents::All).await;

        let result = update_search_with_raw_document(
            &fake_opensearch(&endpoint),
            &pool,
            &fake_s3(&endpoint),
            BUCKET,
            &no_live_word(),
            &saved_pdf_message(FileType::Pdf, "1"),
        )
        .await;

        assert!(
            result.is_err(),
            "{code}: only a missing file is indexed by name"
        );
        let requests = requests.lock().unwrap().clone();
        assert!(
            !requests.iter().any(|(line, _)| line.ends_with("/_bulk")),
            "{code}: the index is untouched: {requests:?}"
        );
    }
}

/// A Word document indexed by name while its converted PDF is missing gets the
/// PDF's pages once the conversion writes it: that upload sends this message.
#[cfg(all(feature = "pdf", not(feature = "no_pdf")))]
#[sqlx::test(
    migrations = "../../crates/macro_db/macro_db_client/migrations",
    fixtures(
        path = "../../../../../../crates/macro_db/macro_db_client/fixtures",
        scripts("basic_versioned_document")
    )
)]
async fn a_word_document_indexed_by_name_gets_its_pages_when_its_conversion_lands(
    pool: sqlx::PgPool,
) {
    let converted: &'static [u8] = Box::leak(
        std::fs::read("fixtures/example.pdf")
            .expect("the fixture exists")
            .into_boxed_slice(),
    );
    let message = saved_pdf_message(FileType::Docx, CONVERTED_DOCUMENT_FILE_NAME);

    let mut written = Vec::new();
    for stored in [Stored::Missing, Stored::File(converted)] {
        let (endpoint, requests) = fake_storage_holding(stored, Parents::All).await;
        let (live_word, _) = fake_live_word(axum::http::StatusCode::NOT_FOUND, "{}").await;

        update_search_with_raw_document(
            &fake_opensearch(&endpoint),
            &pool,
            &fake_s3(&endpoint),
            BUCKET,
            &live_word,
            &message,
        )
        .await
        .unwrap();

        let requests = requests.lock().unwrap().clone();
        let bulk: Vec<serde_json::Value> = requests
            .iter()
            .filter(|(line, _)| line.ends_with("/_bulk"))
            .flat_map(|(_, body)| body.lines().map(|line| serde_json::from_str(line).unwrap()))
            .collect();
        written.push(bulk);
    }

    assert!(indexed_content(&written[0]).is_empty(), "{:?}", written[0]);
    assert!(
        written[0]
            .iter()
            .any(|line| line["document_relation"] == "document"),
        "the missing file leaves a name-only parent: {:?}",
        written[0]
    );
    assert!(
        !indexed_content(&written[1]).is_empty(),
        "the conversion's upload indexes the PDF's pages: {:?}",
        written[1]
    );
}
