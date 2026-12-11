//! The Drive client against a scripted Drive: real-shaped v3 answers served
//! in turn through the real connectors services over `FakeConnectors`.

use super::*;
use http::{HeaderMap, StatusCode};
use integration_catalog::fake::{FakeConnection, FakeConnectors};
use integrations_core::mcp_runtime::Connectors;
use integrations_core::models::{ApiBytesResponse, ApiResponse};
use std::sync::Mutex;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn fixture(name: &str) -> ApiBytesResponse {
    let body = match name {
        "root" => include_str!("fixtures/root.json"),
        "files_page1" => include_str!("fixtures/files_page1.json"),
        "files_page2" => include_str!("fixtures/files_page2.json"),
        other => panic!("no fixture {other}"),
    };
    answer(StatusCode::OK, body)
}

fn answer(status: StatusCode, body: &str) -> ApiBytesResponse {
    ApiResponse {
        status,
        headers: HeaderMap::new(),
        body: body.to_owned(),
    }
    .into()
}

fn bytes(body: &[u8]) -> ApiBytesResponse {
    ApiBytesResponse {
        status: StatusCode::OK,
        headers: HeaderMap::new(),
        body: body.to_vec(),
        over_limit: false,
    }
}

fn connected(responses: Vec<ApiBytesResponse>) -> (FakeConnectors, Arc<Connectors>) {
    let fake = FakeConnectors::new()
        .with_catalog_app(DRIVE_APP)
        .with_connection(
            &user(),
            FakeConnection::app(DRIVE_APP).answering_in_turn(responses),
        );
    let service = Arc::new(fake.build());
    (fake, service)
}

fn connections(service: Arc<Connectors>) -> DriveApi<Connectors> {
    DriveApi::with_interval(service, Duration::ZERO)
}

fn id(value: &str) -> FileId {
    FileId::try_from(value.to_owned()).unwrap()
}

fn urls(fake: &FakeConnectors) -> Vec<String> {
    fake.api_calls().into_iter().map(|call| call.url).collect()
}

#[tokio::test]
async fn inventory_keeps_my_drive_parents_first_and_counts_the_rest() {
    let (fake, service) = connected(
        ["root", "files_page1", "files_page2"]
            .into_iter()
            .map(fixture)
            .collect(),
    );
    let seen = Mutex::new(Vec::new());

    let inventory = connections(service)
        .inventory(&user(), "job", &|progress| {
            seen.lock().unwrap().push(progress.items)
        })
        .await
        .unwrap();

    assert_eq!(inventory.root, id("0AFakeRootFolder01Uk9PVA"));
    let order: Vec<(&str, ItemKind)> = inventory
        .items
        .iter()
        .map(|item| (item.name.as_str(), item.kind))
        .collect();
    // Breadth first from the root, siblings by name.
    assert_eq!(
        order,
        [
            ("All hands", ItemKind::Presentation),
            ("Archive", ItemKind::Folder),
            ("Brief (shortcut)", ItemKind::Shortcut),
            ("Projects", ItemKind::Folder),
            ("Signup form", ItemKind::OtherGoogle),
            ("2025", ItemKind::Folder),
            ("Budget", ItemKind::Spreadsheet),
            ("Brief.pdf", ItemKind::File),
            ("Launch plan", ItemKind::Document),
            ("Couverture été.png", ItemKind::File),
            ("Recording.mp4", ItemKind::File),
        ]
    );
    // A file shared with the user but in someone else's folder, and one with
    // no parent at all, are outside My Drive.
    assert_eq!(inventory.outside_my_drive, 2);
    let brief = inventory
        .items
        .iter()
        .find(|item| item.name == "Brief.pdf")
        .unwrap();
    assert_eq!(brief.parent, Some(id("1FolderProjects0001")));
    assert_eq!(brief.size, Some(2048));
    assert_eq!(brief.mime_type, "application/pdf");
    let projects = inventory
        .items
        .iter()
        .find(|item| item.name == "Projects")
        .unwrap();
    assert_eq!(projects.parent, None);
    assert_eq!(
        projects.created.as_deref(),
        Some("2026-01-02T10:00:00.000Z")
    );
    assert_eq!(*seen.lock().unwrap(), [8, 13]);

    let urls = urls(&fake);
    assert_eq!(
        urls[0],
        "https://www.googleapis.com/drive/v3/files/root?fields=id"
    );
    assert!(urls[1].starts_with("https://www.googleapis.com/drive/v3/files?"));
    assert!(urls[1].contains("q=trashed%3Dfalse"));
    assert!(urls[1].contains("pageSize=1000"));
    assert!(!urls[1].contains("pageToken"));
    assert!(urls[2].ends_with("&pageToken=page-2-token"));
    assert_eq!(urls.len(), 3);
}

#[tokio::test]
async fn a_repeated_page_token_fails_the_read() {
    let page = answer(StatusCode::OK, r#"{"nextPageToken":"same","files":[]}"#);
    let (_, service) = connected(vec![fixture("root"), page.clone(), page]);

    let read = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await;

    assert!(matches!(read, Err(DriveError::Decode(_))));
}

#[tokio::test]
async fn an_unreadable_item_is_skipped_with_a_warning_that_names_nothing() {
    let page = answer(
        StatusCode::OK,
        r#"{"files":[
            {"id":"1DocOk00000000001","name":"Readable","mimeType":"application/vnd.google-apps.document","parents":["0AFakeRootFolder01Uk9PVA"]},
            {"id":"bad id with spaces","name":"Secret plans","mimeType":"application/pdf","parents":["0AFakeRootFolder01Uk9PVA"]}
        ]}"#,
    );
    let (_, service) = connected(vec![fixture("root"), page]);

    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.items.len(), 1);
    assert_eq!(inventory.warnings.len(), 1);
    assert!(!inventory.warnings[0].contains("Secret"));
}

/// `files/{id}?fields=size,capabilities/canDownload` as Drive answers it.
fn now(size: Option<u64>, can_download: bool) -> ApiBytesResponse {
    let size = size.map_or(String::new(), |size| format!(r#""size":"{size}","#));
    answer(
        StatusCode::OK,
        &format!(r#"{{{size}"capabilities":{{"canDownload":{can_download}}}}}"#),
    )
}

#[tokio::test]
async fn export_checks_the_doc_can_be_downloaded_then_keeps_the_bytes() {
    let (fake, service) = connected(vec![now(None, true), bytes(b"# Launch plan\n\nShip it.\n")]);

    let markdown = connections(service)
        .export(
            &user(),
            "job",
            &id("1DocPlan00000000001"),
            ExportFormat::Markdown,
            1024,
        )
        .await
        .unwrap();

    assert_eq!(markdown, b"# Launch plan\n\nShip it.\n");
    let calls = fake.api_calls();
    assert_eq!(
        calls[0].url,
        "https://www.googleapis.com/drive/v3/files/1DocPlan00000000001?fields=size%2Ctrashed%2Ccapabilities%2FcanDownload"
    );
    assert_eq!(
        calls[1].url,
        "https://www.googleapis.com/drive/v3/files/1DocPlan00000000001/export?mimeType=text%2Fmarkdown"
    );
    assert_eq!(calls[1].headers[http::header::ACCEPT], "text/markdown");
}

#[tokio::test]
async fn download_keeps_a_binary_byte_for_byte() {
    let pdf = b"%PDF-1.7\n\xff\xfe\x00\x80".to_vec();
    let (fake, service) = connected(vec![now(Some(pdf.len() as u64), true), bytes(&pdf)]);

    let downloaded = connections(service)
        .download(&user(), "job", &id("1PdfBrief0000000001"), 1024)
        .await
        .unwrap();

    assert_eq!(downloaded, pdf);
    assert_eq!(
        urls(&fake)[1],
        "https://www.googleapis.com/drive/v3/files/1PdfBrief0000000001?alt=media"
    );
}

#[tokio::test]
async fn a_file_that_grew_past_the_limit_since_planning_is_not_downloaded() {
    let (fake, service) = connected(vec![now(Some(11), true)]);

    let downloaded = connections(service)
        .download(&user(), "job", &id("1PdfBrief0000000001"), 10)
        .await;

    assert!(matches!(
        downloaded,
        Err(DriveError::TooLarge { limit: 10 })
    ));
    // Only its metadata was read.
    assert_eq!(fake.api_calls().len(), 1);
}

#[tokio::test]
async fn a_file_without_a_size_is_not_downloaded() {
    let (fake, service) = connected(vec![now(None, true)]);

    let downloaded = connections(service)
        .download(&user(), "job", &id("1PdfBrief0000000001"), 10)
        .await;

    assert!(matches!(downloaded, Err(DriveError::SizeUnknown)));
    assert_eq!(fake.api_calls().len(), 1);
}

#[tokio::test]
async fn a_body_longer_than_the_size_drive_listed_is_dropped_at_the_limit() {
    // Drive lists 10 bytes; the body that arrives is longer.
    let (_, service) = connected(vec![now(Some(10), true), bytes(&[0_u8; 11])]);

    let downloaded = connections(service)
        .download(&user(), "job", &id("1PdfBrief0000000001"), 10)
        .await;

    assert!(matches!(
        downloaded,
        Err(DriveError::TooLarge { limit: 10 })
    ));
}

#[tokio::test]
async fn an_item_whose_owner_turned_off_downloads_is_never_read() {
    let (fake, service) = connected(vec![now(Some(5), false), now(None, false)]);
    let drive = connections(service);

    let file = drive
        .download(&user(), "job", &id("1PdfBrief0000000001"), 10)
        .await;
    let doc = drive
        .export(
            &user(),
            "job",
            &id("1DocPlan00000000001"),
            ExportFormat::Markdown,
            10,
        )
        .await;

    assert!(matches!(file, Err(DriveError::Restricted)));
    assert!(matches!(doc, Err(DriveError::Restricted)));
    assert_eq!(fake.api_calls().len(), 2);
}

#[tokio::test]
async fn refusals_map_to_typed_drive_errors_that_carry_no_google_text() {
    let scope = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"errors":[{"reason":"insufficientPermissions"}]}}"#,
    );
    let too_large = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"errors":[{"reason":"exportSizeLimitExceeded"}]}}"#,
    );
    let item_denied = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"message":"The user does not have sufficient permissions for file Secret plan.docx.","errors":[{"reason":"insufficientFilePermissions"}]}}"#,
    );
    let expired = answer(StatusCode::UNAUTHORIZED, r#"{"error":{"code":401}}"#);
    let gone = answer(
        StatusCode::NOT_FOUND,
        r#"{"error":{"code":404,"message":"File not found: 1DocPlan00000000001."}}"#,
    );
    let (_, service) = connected(vec![
        scope,
        now(None, true),
        too_large,
        now(None, true),
        item_denied,
        expired,
        gone,
    ]);
    let drive = connections(service);
    let doc = id("1DocPlan00000000001");

    let scope = drive.inventory(&user(), "job", &|_| {}).await;
    let too_large = drive
        .export(&user(), "job", &doc, ExportFormat::Markdown, 1024)
        .await;
    let item_denied = drive
        .export(&user(), "job", &doc, ExportFormat::Markdown, 1024)
        .await;
    let expired = drive
        .export(&user(), "job", &doc, ExportFormat::Markdown, 1024)
        .await;
    let gone = drive
        .export(&user(), "job", &doc, ExportFormat::Markdown, 1024)
        .await;

    assert!(matches!(scope, Err(DriveError::MissingScope)));
    assert!(matches!(too_large, Err(DriveError::ExportTooLarge)));
    assert!(matches!(item_denied, Err(DriveError::AccessDenied)));
    assert!(matches!(expired, Err(DriveError::AccessLost)));
    assert!(matches!(gone, Err(DriveError::NotFound)));
    for error in [item_denied, gone] {
        let error = error.unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("Secret"), "{shown}");
        assert!(!shown.contains("1DocPlan00000000001"), "{shown}");
    }
}

#[tokio::test(start_paused = true)]
async fn quota_and_outages_that_outlast_every_retry_keep_their_kind() {
    let quota = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}"#,
    );
    let busy = answer(StatusCode::TOO_MANY_REQUESTS, r#"{"error":{"code":429}}"#);
    let down = answer(StatusCode::SERVICE_UNAVAILABLE, r#"{"error":{"code":503}}"#);
    let (_, service) = connected(
        std::iter::repeat_n(quota, 5)
            .chain(std::iter::repeat_n(busy, 5))
            .chain(std::iter::repeat_n(down, 5))
            .collect(),
    );
    let drive = connections(service);

    for expected in ["quota", "busy", "down"] {
        let read = drive.inventory(&user(), "job", &|_| {}).await;
        match expected {
            "quota" | "busy" => assert!(matches!(read, Err(DriveError::RateLimited)), "{read:?}"),
            _ => assert!(matches!(read, Err(DriveError::Unavailable)), "{read:?}"),
        }
    }
}

#[tokio::test]
async fn a_rejected_page_token_starts_the_listing_over() {
    let rejected = answer(
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Invalid Value","errors":[{"reason":"invalid","location":"pageToken"}]}}"#,
    );
    let (fake, service) = connected(vec![
        fixture("root"),
        fixture("files_page1"),
        rejected,
        fixture("files_page1"),
        fixture("files_page2"),
    ]);

    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    // What the first pass gave is dropped; nothing is listed twice.
    assert_eq!(inventory.items.len(), 11);
    let urls = urls(&fake);
    assert!(!urls[3].contains("pageToken"));
    assert!(urls[4].ends_with("&pageToken=page-2-token"));
}

#[tokio::test]
async fn an_empty_page_in_the_middle_is_followed_to_the_next() {
    let empty = answer(
        StatusCode::OK,
        r#"{"incompleteSearch":false,"nextPageToken":"page-2-token","files":[]}"#,
    );
    let (_, service) = connected(vec![fixture("root"), empty, fixture("files_page2")]);

    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    // Page 2 alone reaches only its top-level deck from the root.
    assert_eq!(inventory.items.len(), 1);
    assert_eq!(inventory.outside_my_drive, 4);
}

#[tokio::test]
async fn a_listing_google_keeps_marking_incomplete_fails_as_incomplete() {
    let partial = answer(StatusCode::OK, r#"{"incompleteSearch":true,"files":[]}"#);
    let (fake, service) = connected(vec![
        fixture("root"),
        partial.clone(),
        partial.clone(),
        partial,
    ]);

    let read = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await;

    assert!(
        matches!(read, Err(DriveError::ListingIncomplete)),
        "{read:?}"
    );
    // The first page and two fresh starts.
    assert_eq!(fake.api_calls().len(), 4);
}

#[tokio::test]
async fn an_item_without_download_capability_is_listed_as_such() {
    let (_, service) = connected(
        ["root", "files_page1", "files_page2"]
            .into_iter()
            .map(fixture)
            .collect(),
    );

    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    let cover = inventory
        .items
        .iter()
        .find(|item| item.id == id("1ImageCover000001"))
        .unwrap();
    assert!(!cover.can_download);
    assert!(
        inventory
            .items
            .iter()
            .filter(|item| item.id != id("1ImageCover000001"))
            .all(|item| item.can_download)
    );
}

#[tokio::test]
async fn a_user_without_drive_is_not_connected() {
    let service = Arc::new(FakeConnectors::new().with_catalog_app(DRIVE_APP).build());

    let drive = connections(service);

    assert!(!drive.connected(&user()).await.unwrap());
    assert!(matches!(
        drive.inventory(&user(), "job", &|_| {}).await,
        Err(DriveError::NotConnected)
    ));
}

#[tokio::test]
async fn a_drive_connection_that_cannot_download_files_is_not_connected() {
    // A Drive connection whose API cannot download file contents: a plan
    // through it could be approved and then copy no file.
    let service = Arc::new(
        FakeConnectors::new()
            .with_connection(
                &user(),
                FakeConnection::app(DRIVE_APP).downloading_no_bytes(),
            )
            .build(),
    );

    let drive = connections(service);

    assert!(!drive.connected(&user()).await.unwrap());
    assert!(matches!(
        drive.inventory(&user(), "job", &|_| {}).await,
        Err(DriveError::NotConnected)
    ));
}

#[tokio::test(start_paused = true)]
async fn googles_structured_reasons_decide_not_the_text_around_them() {
    // Google's documented daily project quota body: not retried, still a
    // quota failure.
    let daily = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"errors":[{"domain":"usageLimits","reason":"dailyLimitExceeded","message":"Daily Limit Exceeded"}],"code":403,"message":"Daily Limit Exceeded"}}"#,
    );
    // An item refusal whose message happens to quote a rate-limit reason.
    let denied = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"errors":[{"domain":"global","reason":"insufficientFilePermissions","message":"Not userRateLimitExceeded: no access to the file"}],"code":403,"message":"The user does not have sufficient permissions for this file."}}"#,
    );
    // Google's scope failure carries an ErrorInfo detail.
    let scope = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"message":"Request had insufficient authentication scopes.","status":"PERMISSION_DENIED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT","domain":"googleapis.com"}]}}"#,
    );
    let (fake, service) = connected(vec![daily, denied, scope]);
    let drive = connections(service);

    let daily = drive.inventory(&user(), "job", &|_| {}).await;
    let denied = drive.inventory(&user(), "job", &|_| {}).await;
    let scope = drive.inventory(&user(), "job", &|_| {}).await;

    assert!(matches!(daily, Err(DriveError::ProjectQuota)), "{daily:?}");
    assert!(
        matches!(denied, Err(DriveError::AccessDenied)),
        "{denied:?}"
    );
    assert!(matches!(scope, Err(DriveError::MissingScope)), "{scope:?}");
    // None of the three was retried.
    assert_eq!(fake.api_calls().len(), 3);
}

#[tokio::test]
async fn a_paging_error_that_is_not_about_the_token_is_not_restarted() {
    let bad = answer(
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Invalid Value","errors":[{"reason":"invalid","location":"q","locationType":"parameter"}]}}"#,
    );
    let (fake, service) = connected(vec![fixture("root"), fixture("files_page1"), bad]);

    let read = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await;

    assert!(
        matches!(
            read,
            Err(DriveError::InvalidValue {
                page_token: Some(false)
            })
        ),
        "{read:?}"
    );
    assert_eq!(fake.api_calls().len(), 3);
}

#[tokio::test]
async fn a_token_google_keeps_rejecting_fails_the_listing_as_incomplete() {
    let rejected = answer(
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Invalid Value","errors":[{"reason":"invalid","location":"pageToken","locationType":"parameter"}]}}"#,
    );
    let mut answers = vec![fixture("root")];
    for _ in 0..3 {
        answers.push(fixture("files_page1"));
        answers.push(rejected.clone());
    }
    let (_, service) = connected(answers);

    let read = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await;

    assert!(
        matches!(read, Err(DriveError::ListingIncomplete)),
        "{read:?}"
    );
}

/// The stand-in's (and Google's documented) answer to a stale paging token:
/// 400 `invalid` with no location.
fn stale_token() -> ApiBytesResponse {
    answer(
        StatusCode::BAD_REQUEST,
        r#"{"error":{"code":400,"message":"Invalid Value","errors":[{"domain":"global","reason":"invalid","message":"Invalid Value"}],"status":"INVALID_ARGUMENT"}}"#,
    )
}

#[tokio::test]
async fn an_invalid_value_without_a_location_on_a_continuation_restarts_the_listing() {
    let (fake, service) = connected(vec![
        fixture("root"),
        fixture("files_page1"),
        stale_token(),
        fixture("files_page1"),
        fixture("files_page2"),
    ]);

    let inventory = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.items.len(), 11);
    assert_eq!(fake.api_calls().len(), 5);
}

#[tokio::test]
async fn the_same_answer_on_the_first_page_is_not_a_paging_token_and_fails() {
    let (fake, service) = connected(vec![fixture("root"), stale_token()]);

    let read = connections(service)
        .inventory(&user(), "job", &|_| {})
        .await;

    assert!(
        matches!(read, Err(DriveError::InvalidValue { page_token: None })),
        "{read:?}"
    );
    assert_eq!(fake.api_calls().len(), 2);
}

#[tokio::test]
async fn an_item_moved_to_the_trash_since_planning_is_never_read() {
    // Drive still serves a trashed item by id, saying it is trashed.
    let trashed = answer(
        StatusCode::OK,
        r#"{"size":"5","trashed":true,"capabilities":{"canDownload":true}}"#,
    );
    let (fake, service) = connected(vec![trashed.clone(), trashed]);
    let drive = connections(service);

    let file = drive
        .download(&user(), "job", &id("1PdfBrief0000000001"), 10)
        .await;
    let doc = drive
        .export(
            &user(),
            "job",
            &id("1DocPlan00000000001"),
            ExportFormat::Markdown,
            10,
        )
        .await;

    assert!(matches!(file, Err(DriveError::Trashed)), "{file:?}");
    assert!(matches!(doc, Err(DriveError::Trashed)), "{doc:?}");
    // Only metadata was read.
    assert_eq!(fake.api_calls().len(), 2);
}

#[tokio::test]
async fn an_export_longer_than_its_limit_is_too_large() {
    let (_, service) = connected(vec![now(None, true), bytes(&[b'#'; 11])]);

    let exported = connections(service)
        .export(
            &user(),
            "job",
            &id("1DocPlan00000000001"),
            ExportFormat::Markdown,
            10,
        )
        .await;

    assert!(
        matches!(exported, Err(DriveError::ExportTooLarge)),
        "{exported:?}"
    );
}

/// The connector's Google provider: one OAuth client whose MCP servers are
/// Google's products, Drive among them.
fn google_on_the_connector(fake: FakeConnectors) -> FakeConnectors {
    fake.with_connector_provider("google", true, &["drive", "docs", "sheets"])
}

#[tokio::test]
async fn drive_is_read_through_the_connectors_google() {
    let pdf = b"%PDF-1.7 fake".to_vec();
    let fake = google_on_the_connector(FakeConnectors::new()).with_connection(
        &user(),
        FakeConnection::app("google").answering_in_turn(vec![
            fixture("root"),
            fixture("files_page1"),
            fixture("files_page2"),
            now(Some(pdf.len() as u64), true),
            bytes(&pdf),
        ]),
    );
    let drive = connections(Arc::new(fake.build()));

    assert!(drive.connected(&user()).await.unwrap());
    let inventory = drive.inventory(&user(), "job", &|_| {}).await.unwrap();
    assert_eq!(inventory.root, id("0AFakeRootFolder01Uk9PVA"));
    let downloaded = drive
        .download(&user(), "job", &id("1PdfBrief0000000001"), 1024)
        .await
        .unwrap();

    assert_eq!(downloaded, pdf);
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 5);
    assert!(calls.iter().all(|call| {
        call.key.to_string() == "google"
            && call
                .url
                .starts_with("https://www.googleapis.com/drive/v3/files")
    }));
}

#[tokio::test]
async fn a_drive_connection_beside_the_connectors_google_is_not_connected() {
    let fake = google_on_the_connector(FakeConnectors::new())
        .with_connection(&user(), FakeConnection::app(DRIVE_APP));
    let drive = connections(Arc::new(fake.build()));

    assert!(!drive.connected(&user()).await.unwrap());
    assert!(matches!(
        drive.inventory(&user(), "job", &|_| {}).await,
        Err(DriveError::NotConnected)
    ));
}
