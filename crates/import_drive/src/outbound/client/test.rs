//! The Drive client against a scripted Drive: real-shaped v3 answers served
//! in turn through the real connectors services over `FakeConnectors`.

use super::*;
use connectors::fake::{FakeConnection, FakeConnectors};
use connectors::{ApiBytesResponse, ApiResponse, Connectors};
use http::{HeaderMap, StatusCode};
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
        .inventory(&user(), &|progress| {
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

    let read = connections(service).inventory(&user(), &|_| {}).await;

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
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.items.len(), 1);
    assert_eq!(inventory.warnings.len(), 1);
    assert!(!inventory.warnings[0].contains("Secret"));
}

#[tokio::test]
async fn export_asks_drive_for_the_format_and_keeps_the_bytes() {
    let (fake, service) = connected(vec![bytes(b"# Launch plan\n\nShip it.\n")]);

    let markdown = connections(service)
        .export(&user(), &id("1DocPlan00000000001"), ExportFormat::Markdown)
        .await
        .unwrap();

    assert_eq!(markdown, b"# Launch plan\n\nShip it.\n");
    let calls = fake.api_calls();
    assert_eq!(
        calls[0].url,
        "https://www.googleapis.com/drive/v3/files/1DocPlan00000000001/export?mimeType=text%2Fmarkdown"
    );
    assert_eq!(calls[0].headers[http::header::ACCEPT], "text/markdown");
}

#[tokio::test]
async fn download_keeps_a_binary_byte_for_byte() {
    let pdf = b"%PDF-1.7\n\xff\xfe\x00\x80".to_vec();
    let (fake, service) = connected(vec![bytes(&pdf)]);

    let downloaded = connections(service)
        .download(&user(), &id("1PdfBrief0000000001"), 1024)
        .await
        .unwrap();

    assert_eq!(downloaded, pdf);
    assert_eq!(
        urls(&fake),
        ["https://www.googleapis.com/drive/v3/files/1PdfBrief0000000001?alt=media"]
    );
}

#[tokio::test]
async fn download_refuses_a_body_over_the_limit() {
    let (_, service) = connected(vec![bytes(&[0_u8; 11])]);

    let downloaded = connections(service)
        .download(&user(), &id("1PdfBrief0000000001"), 10)
        .await;

    assert!(matches!(
        downloaded,
        Err(DriveError::TooLarge {
            bytes: 11,
            limit: 10
        })
    ));
}

#[tokio::test]
async fn refusals_map_to_typed_drive_errors() {
    let scope = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"errors":[{"reason":"insufficientPermissions"}]}}"#,
    );
    let too_large = answer(
        StatusCode::FORBIDDEN,
        r#"{"error":{"code":403,"errors":[{"reason":"exportSizeLimitExceeded"}]}}"#,
    );
    let expired = answer(StatusCode::UNAUTHORIZED, r#"{"error":{"code":401}}"#);
    let gone = answer(
        StatusCode::NOT_FOUND,
        r#"{"error":{"code":404,"message":"File not found: 1DocPlan00000000001."}}"#,
    );
    let (_, service) = connected(vec![scope, too_large, expired, gone]);
    let drive = connections(service);
    let doc = id("1DocPlan00000000001");

    let scope = drive.inventory(&user(), &|_| {}).await;
    let too_large = drive.export(&user(), &doc, ExportFormat::Markdown).await;
    let expired = drive.export(&user(), &doc, ExportFormat::Markdown).await;
    let gone = drive.export(&user(), &doc, ExportFormat::Markdown).await;

    assert!(matches!(scope, Err(DriveError::MissingScope)));
    assert!(matches!(too_large, Err(DriveError::ExportTooLarge)));
    assert!(matches!(expired, Err(DriveError::NotConnected)));
    assert!(matches!(
        gone,
        Err(DriveError::Upstream { status: 404, .. })
    ));
}

#[tokio::test]
async fn a_user_without_drive_is_not_connected() {
    let service = Arc::new(FakeConnectors::new().with_catalog_app(DRIVE_APP).build());

    let drive = connections(service);

    assert!(!drive.connected(&user()).await.unwrap());
    assert!(matches!(
        drive.inventory(&user(), &|_| {}).await,
        Err(DriveError::NotConnected)
    ));
}
