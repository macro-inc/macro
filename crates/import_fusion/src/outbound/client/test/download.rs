//! Downloading one file: the size checks before anything is fetched, the
//! signed download answer, and its parts joined in byte order.

use super::*;
use crate::outbound::signed::HttpSignedDownload;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CHUNK_1: &str = "https://synthetic-bucket.s3.example.test/chunk/synthetic-chunk-1?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Expires=600&X-Amz-Signature=synthetic-signature-1";
const CHUNK_2: &str = "https://synthetic-bucket.s3.example.test/chunk/synthetic-chunk-2?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Expires=600&X-Amz-Signature=synthetic-signature-2";
const COMPLETE: &str = "https://synthetic-bucket.s3.example.test/2b/0c/synthetic-object?response-content-disposition=attachment%3B%20filename%3D%22synthetic-object%22&X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Date=20260105T100000Z&X-Amz-SignedHeaders=host&X-Amz-Expires=600&X-Amz-Signature=synthetic-signature";

/// Answers each signed URL from a table, keeping the limit each fetch was
/// given. It returns what the table says even past the limit, so the
/// client's own check is what refuses it.
#[derive(Default)]
struct FakeDownload {
    bodies: HashMap<String, Result<Vec<u8>, FusionError>>,
    fetched: Mutex<Vec<(String, u64)>>,
}

impl FakeDownload {
    fn serving(bodies: &[(&str, Result<&[u8], FusionError>)]) -> Arc<Self> {
        Arc::new(Self {
            bodies: bodies
                .iter()
                .map(|(url, body)| ((*url).to_owned(), body.clone().map(<[u8]>::to_vec)))
                .collect(),
            fetched: Mutex::default(),
        })
    }

    fn fetched(&self) -> Vec<(String, u64)> {
        self.fetched.lock().unwrap().clone()
    }
}

#[async_trait]
impl SignedDownload for FakeDownload {
    async fn fetch(&self, url: &SignedUrl, limit: u64) -> Result<Vec<u8>, FusionError> {
        let url = url.expose().to_string();
        self.fetched.lock().unwrap().push((url.clone(), limit));
        self.bodies
            .get(&url)
            .cloned()
            .unwrap_or(Err(FusionError::Upstream { status: 404 }))
    }
}

fn file(storage: Option<StorageObject>, size: Option<u64>) -> FusionFile {
    FusionFile {
        item_id: "urn:adsk.wipprod:dm.lineage:SyntheticItemA".into(),
        folder: NodeId::Folder(TOP.into()),
        version_id: "urn:adsk.wipprod:fs.file:vf.SyntheticItemA?version=3".into(),
        version_number: Some(3),
        name: "Bracket.step".into(),
        file_type: Some("step".into()),
        size,
        storage,
    }
}

fn stored() -> FusionFile {
    file(object("dir/sub/synthetic a.f3d"), Some(8))
}

const SIGNED_PATH: &str = "/oss/v2/buckets/wip.dm.prod/objects/dir%2Fsub%2Fsynthetic%20a.f3d/signeds3download?minutesExpiration=10";

/// Download `file` with the signed download request answered by `answers`
/// in turn.
async fn download(
    answers: Vec<ApiResponse>,
    fetch: Arc<FakeDownload>,
    file: &FusionFile,
) -> (FakeConnectors, Result<Vec<u8>, FusionError>) {
    let fake = FakeConnectors::new()
        .with_connect_app(AUTODESK_APP, true)
        .with_macro_connect_enabled(&user())
        .with_connection(
            &user(),
            FakeConnection::app(AUTODESK_APP).answering_in_turn(answers),
        );
    let fusion = FusionApi::with_interval(Arc::new(fake.build()), aps(), fetch, Duration::ZERO);
    let bytes = fusion.download(&user(), file).await;
    (fake, bytes)
}

#[tokio::test]
async fn a_version_with_no_storage_or_over_the_cap_asks_for_nothing() {
    let fetch = FakeDownload::serving(&[]);
    for (file, expected) in [
        (file(None, Some(8)), FusionError::NoStorage),
        (
            file(object("synthetic"), Some(MAX_DOWNLOAD_BYTES + 1)),
            FusionError::TooLarge,
        ),
    ] {
        let (fake, bytes) = download(vec![ok(SIGNED_COMPLETE)], fetch.clone(), &file).await;

        assert_eq!(bytes, Err(expected));
        assert!(fake.api_calls().is_empty());
    }
    assert!(fetch.fetched().is_empty());
}

#[tokio::test]
async fn a_complete_answer_is_fetched_whole() {
    let fetch = FakeDownload::serving(&[(COMPLETE, Ok(b"abcdefgh"))]);

    let (fake, bytes) = download(vec![ok(SIGNED_COMPLETE)], fetch.clone(), &stored()).await;

    assert_eq!(bytes.unwrap(), b"abcdefgh");
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, Method::GET);
    assert_eq!(
        calls[0].url,
        format!("https://developer.api.autodesk.com{SIGNED_PATH}")
    );
    assert_eq!(fetch.fetched(), [(COMPLETE.to_owned(), MAX_DOWNLOAD_BYTES)]);
}

#[tokio::test]
async fn chunks_are_joined_in_byte_order_within_what_is_left_of_the_cap() {
    let fetch = FakeDownload::serving(&[(CHUNK_2, Ok(b"efgh")), (CHUNK_1, Ok(b"abcd"))]);

    let (_, bytes) = download(vec![ok(SIGNED_CHUNKED)], fetch.clone(), &stored()).await;

    assert_eq!(bytes.unwrap(), b"abcdefgh");
    assert_eq!(
        fetch.fetched(),
        [
            (CHUNK_1.to_owned(), MAX_DOWNLOAD_BYTES),
            (CHUNK_2.to_owned(), MAX_DOWNLOAD_BYTES - 4),
        ]
    );
}

#[tokio::test]
async fn an_answer_over_the_cap_is_refused_before_any_fetch() {
    let over = MAX_DOWNLOAD_BYTES + 1;
    let by_size = serde_json::json!({ "status": "complete", "url": COMPLETE, "size": over });
    let by_ranges = serde_json::json!({
        "status": "chunked",
        "urls": { format!("0-{MAX_DOWNLOAD_BYTES}"): CHUNK_1 },
    });
    // A file whose size the version did not say.
    let size_unsaid = file(object("synthetic"), None);

    for answer in [by_size, by_ranges] {
        let fetch = FakeDownload::serving(&[]);
        let (_, bytes) = download(vec![ok(&answer.to_string())], fetch.clone(), &size_unsaid).await;

        assert_eq!(bytes, Err(FusionError::TooLarge), "{answer}");
        assert!(fetch.fetched().is_empty());
    }
}

#[tokio::test]
async fn a_part_that_brings_more_than_is_left_is_too_large() {
    // The port is told the limit; one that ignores it is still refused.
    let oversized = Arc::new(FakeDownload {
        bodies: HashMap::from([(
            COMPLETE.to_owned(),
            Ok(vec![0; usize::try_from(MAX_DOWNLOAD_BYTES + 1).unwrap()]),
        )]),
        fetched: Mutex::default(),
    });

    let (_, bytes) = download(vec![ok(SIGNED_COMPLETE)], oversized, &stored()).await;

    assert_eq!(bytes, Err(FusionError::TooLarge));
}

#[tokio::test]
async fn a_body_short_of_its_range_or_size_fails_the_download() {
    let short_chunk = FakeDownload::serving(&[(CHUNK_1, Ok(b"ab")), (CHUNK_2, Ok(b"efgh"))]);
    let short_whole = FakeDownload::serving(&[(COMPLETE, Ok(b"abcde"))]);

    for (answer, fetch) in [
        (SIGNED_CHUNKED, short_chunk),
        (SIGNED_COMPLETE, short_whole),
    ] {
        let (_, bytes) = download(vec![ok(answer)], fetch, &stored()).await;

        assert_eq!(
            bytes,
            Err(FusionError::Decode(
                "a downloaded part's length does not match its answer"
            ))
        );
    }
}

#[tokio::test]
async fn a_part_that_fails_fails_the_download() {
    for failure in [
        FusionError::Transport,
        FusionError::Unavailable { status: 503 },
    ] {
        let fetch =
            FakeDownload::serving(&[(CHUNK_1, Ok(b"abcd")), (CHUNK_2, Err(failure.clone()))]);

        let (_, bytes) = download(vec![ok(SIGNED_CHUNKED)], fetch, &stored()).await;

        assert_eq!(bytes, Err(failure));
    }
}

#[tokio::test(start_paused = true)]
async fn a_signed_download_answer_that_fails_or_is_malformed_fetches_nothing() {
    let limited = answer(StatusCode::TOO_MANY_REQUESTS, ERROR);
    let cases = [
        (
            vec![answer(StatusCode::UNAUTHORIZED, ERROR)],
            FusionError::NeedsReauth,
        ),
        (
            vec![answer(StatusCode::FORBIDDEN, ERROR)],
            FusionError::Forbidden,
        ),
        (
            vec![answer(StatusCode::NOT_FOUND, ERROR)],
            FusionError::NotFound,
        ),
        (vec![limited; 5], FusionError::RateLimited),
        (
            vec![answer(StatusCode::SERVICE_UNAVAILABLE, ""); 5],
            FusionError::Unavailable { status: 503 },
        ),
        (
            vec![ok("<html>")],
            FusionError::Decode("an Autodesk answer is not JSON"),
        ),
        (
            vec![ok("{}")],
            FusionError::Decode("Autodesk's signed download answer has an unexpected shape"),
        ),
        (
            vec![ok(r#"{"status": "pending"}"#)],
            FusionError::Decode("a download answer has an unknown status"),
        ),
        // Plain http is fetched only from the APS base's origin.
        (
            vec![ok(
                r#"{"status": "complete", "url": "http://synthetic-bucket.example.test/o"}"#,
            )],
            FusionError::Decode("a signed download URL is not a plain https URL"),
        ),
    ];

    for (answers, expected) in cases {
        let fetch = FakeDownload::serving(&[]);

        let (_, bytes) = download(answers, fetch.clone(), &stored()).await;

        assert_eq!(bytes, Err(expected.clone()), "{expected:?}");
        assert!(fetch.fetched().is_empty());
    }
}

#[tokio::test]
async fn through_a_mock_base_an_http_signed_url_on_its_origin_downloads() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/mock-signed-s3/synthetic-object"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"abcdefgh".to_vec()))
        .expect(1)
        .mount(&server)
        .await;
    let base = ApiBase::parse(&server.uri()).unwrap();
    let on_origin = serde_json::json!({
        "status": "complete",
        "url": format!("{}/mock-signed-s3/synthetic-object?signature=synthetic", server.uri()),
        "size": 8,
    });
    // Another port on the same host is another origin.
    let off_origin = serde_json::json!({
        "status": "complete",
        "url": "http://127.0.0.1:1/mock-signed-s3/synthetic-object",
    });
    let fake = FakeConnectors::new()
        .with_connect_app(AUTODESK_APP, true)
        .with_macro_connect_enabled(&user())
        .with_connection(
            &user(),
            FakeConnection::app(AUTODESK_APP)
                .answering_in_turn([ok(&on_origin.to_string()), ok(&off_origin.to_string())]),
        );
    let fusion = FusionApi::with_interval(
        Arc::new(fake.build()),
        base,
        Arc::new(HttpSignedDownload::new().unwrap()),
        Duration::ZERO,
    );

    let downloaded = fusion.download(&user(), &stored()).await;
    let refused = fusion.download(&user(), &stored()).await;

    assert_eq!(downloaded.unwrap(), b"abcdefgh");
    assert!(
        matches!(refused, Err(FusionError::Decode(_))),
        "{refused:?}"
    );
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 2);
    for call in calls {
        assert_eq!(call.url, format!("{}{SIGNED_PATH}", server.uri()));
    }
}
