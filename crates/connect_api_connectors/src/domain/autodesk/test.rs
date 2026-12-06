//! Fixtures follow APS's documented Data Management v2 and OSS v2 answers,
//! with synthetic ids.

use std::collections::HashSet;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, header_exists, method, path, query_param},
};

use super::{
    ApsAnswer, ApsError, Item, MAX_DOWNLOAD_BYTES, Signed, ToolError, call, entry, fetchable,
    file_type, has_tool, hub, item, next_page, refusal, signed, storage_location, tools,
};
use crate::outbound::autodesk::AutodeskApi;

const PROJECT: &str = "b.project-1";
const ITEM: &str = "urn:adsk.wipprod:dm.lineage:item-1";
const VERSION: &str = "urn:adsk.wipprod:fs.file:vf.item-1?version=3";
const STORAGE: &str = "urn:adsk.objects:os.object:wip.dm.prod/parts/bracket.f3d";

fn failed(result: Result<Value, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        Err(ToolError::Unauthorized) => panic!("unauthorized"),
        Ok(value) => panic!("succeeded: {value}"),
    }
}

fn failure<T: std::fmt::Debug>(result: Result<T, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        Err(ToolError::Unauthorized) => panic!("unauthorized"),
        Ok(value) => panic!("succeeded: {value:?}"),
    }
}

fn refused(status: u16, retry_after: Option<&str>, body: Value) -> ApsError {
    ApsError::Refused(ApsAnswer {
        status,
        retry_after: retry_after.map(str::to_owned),
        body: body.to_string().into_bytes(),
    })
}

fn version(attributes: Value, storage: Option<&str>) -> Value {
    let mut version = json!({"type": "versions", "id": VERSION, "attributes": attributes});
    if let Some(storage) = storage {
        version["relationships"] = json!({"storage": {"data": {"type": "objects", "id": storage}}});
    }
    version
}

fn item_body(version: Value) -> Value {
    json!({
        "jsonapi": {"version": "1.0"},
        "data": {
            "type": "items",
            "id": ITEM,
            "attributes": {
                "displayName": "Bracket",
                "extension": {"type": "items:autodesk.fusion360:Design", "version": "1.0"},
            },
            "relationships": {"tip": {"data": {"type": "versions", "id": VERSION}}},
        },
        "included": [version],
    })
}

fn fusion_design(storage: Option<&str>) -> Value {
    version(
        json!({
            "name": "Bracket",
            "displayName": "Bracket",
            "versionNumber": 3,
            "storageSize": 2048,
            "extension": {"type": "versions:autodesk.fusion360:Design", "version": "1.0"},
        }),
        storage,
    )
}

#[test]
fn every_tool_reads_and_is_callable() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 6);
    assert_eq!(names.len(), definitions.len());
    for tool in &definitions {
        assert!(has_tool(tool["name"].as_str().unwrap()));
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["annotations"]["destructiveHint"], false);
    }
    assert!(!has_tool("delete_item"));
}

#[test]
fn a_hub_names_its_kind_and_region() {
    let raw = json!({
        "type": "hubs",
        "id": "a.hub-1",
        "attributes": {
            "name": "Macro's team",
            "region": "US",
            "extension": {"type": "hubs:autodesk.fusion360:Hub", "version": "1.0"},
        },
    });
    assert_eq!(
        hub(&raw),
        json!({"id": "a.hub-1", "name": "Macro's team", "type": "hubs:autodesk.fusion360:Hub", "region": "US"})
    );
}

#[test]
fn the_next_page_comes_from_links_next() {
    let href = |href: &str| json!({"links": {"next": {"href": href}}});
    assert_eq!(
        next_page(
            &href(
                "https://developer.api.autodesk.com/data/v1/projects/p/folders/f/contents?page%5Bnumber%5D=4&page%5Blimit%5D=50"
            ),
            3
        ),
        Some(4)
    );
    // No page number in the link, or one that would go back: the next one.
    assert_eq!(next_page(&href("https://example.com/next"), 0), Some(1));
    assert_eq!(
        next_page(&href("https://example.com/?page[number]=1"), 1),
        Some(2)
    );
    assert_eq!(
        next_page(
            &json!({"links": {"next": "https://example.com/?page[number]=2"}}),
            1
        ),
        Some(2)
    );
    assert_eq!(
        next_page(&json!({"links": {"self": {"href": "x"}}}), 0),
        None
    );
    assert_eq!(
        next_page(&json!({"links": {"next": {"href": ""}}}), 0),
        None
    );
    assert_eq!(next_page(&json!({}), 0), None);
}

#[test]
fn folder_entries_carry_an_items_latest_version() {
    let included = json!([fusion_design(None)]);
    let folder = json!({
        "type": "folders",
        "id": "urn:adsk.wipprod:fs.folder:co.folder-1",
        "attributes": {
            "name": "Parts",
            "displayName": "Parts",
            "lastModifiedTime": "2026-11-30T10:00:00.000Z",
            "extension": {"type": "folders:autodesk.core:Folder", "version": "1.0"},
        },
    });
    assert_eq!(
        entry(&folder, &included),
        json!({
            "kind": "folder",
            "id": "urn:adsk.wipprod:fs.folder:co.folder-1",
            "name": "Parts",
            "item_type": "folders:autodesk.core:Folder",
            "last_modified": "2026-11-30T10:00:00.000Z",
        })
    );
    let body = item_body(fusion_design(None));
    let listed = entry(&body["data"], &included);
    assert_eq!(listed["kind"], "item");
    assert_eq!(listed["name"], "Bracket");
    assert_eq!(listed["version_id"], VERSION);
    assert_eq!(listed["version_number"], 3);
    // Without the version in `included`, the item alone.
    let alone = entry(&body["data"], &json!([]));
    assert!(alone.get("version_id").is_none());
}

#[test]
fn a_storage_urn_splits_at_the_buckets_one_slash() {
    assert_eq!(
        storage_location(STORAGE).unwrap(),
        ("wip.dm.prod", "parts/bracket.f3d")
    );
    for bad in [
        "urn:adsk.objects:os.object:wip.dm.prod",
        "urn:adsk.objects:os.object:/key",
        "urn:adsk.objects:os.object:bucket/",
        "urn:adsk.wipprod:fs.file:vf.x",
        "",
    ] {
        assert!(
            failure(storage_location(bad)).contains("storage location"),
            "{bad}"
        );
    }
}

#[test]
fn file_type_prefers_the_version_then_the_object_then_fusion_then_the_name() {
    let attributes = |attributes: Value| json!({"attributes": attributes});
    assert_eq!(
        file_type(
            &attributes(json!({"fileType": "PDF"})),
            Some("x.dwg"),
            "a.txt"
        ),
        Some("pdf".to_owned())
    );
    assert_eq!(
        file_type(
            &attributes(json!({"fileType": " "})),
            Some("dir/x.DWG"),
            "a.txt"
        ),
        Some("dwg".to_owned())
    );
    let fusion = attributes(json!({"extension": {"type": "versions:autodesk.fusion360:Design"}}));
    assert_eq!(
        file_type(&fusion, Some("1a2b3c"), "Bracket"),
        Some("f3d".to_owned())
    );
    assert_eq!(
        file_type(&attributes(json!({})), Some("1a2b3c"), "Notes.TXT"),
        Some("txt".to_owned())
    );
    assert_eq!(file_type(&attributes(json!({})), None, "Bracket"), None);
    assert_eq!(file_type(&attributes(json!({})), None, ".hidden"), None);
}

#[test]
fn an_item_is_its_tip_version() {
    let parsed = item(&item_body(fusion_design(Some(STORAGE)))).unwrap();
    assert_eq!(
        parsed,
        Item {
            id: ITEM.to_owned(),
            name: "Bracket".to_owned(),
            version_id: VERSION.to_owned(),
            version_number: Some(3),
            file_type: Some("f3d".to_owned()),
            size: Some(2048),
            storage_urn: Some(STORAGE.to_owned()),
        }
    );
    // A drawing has no stored file of its own.
    let drawing = item(&item_body(version(
        json!({"name": "Bracket Drawing", "versionNumber": 1,
               "extension": {"type": "versions:autodesk.fusion360:Drawing"}}),
        None,
    )))
    .unwrap();
    assert_eq!(drawing.storage_urn, None);
    assert_eq!(drawing.size, None);
}

#[test]
fn an_item_without_its_tip_is_refused() {
    let mut body = item_body(fusion_design(Some(STORAGE)));
    body["included"] = json!([]);
    assert!(failure(item(&body)).contains("no latest version"));
    body["data"]["relationships"] = json!({});
    assert!(failure(item(&body)).contains("no latest version"));
    assert!(failure(item(&json!({"errors": []}))).contains("no item"));
}

#[test]
fn signed_urls_come_one_or_in_byte_order() {
    let (one, size) =
        signed(&json!({"status": "complete", "url": "https://s3/one", "size": 9})).unwrap();
    assert_eq!(one, Signed::One("https://s3/one".to_owned()));
    assert_eq!(size, Some(9));
    let (parts, _) = signed(&json!({"status": "chunked", "urls": {
        "10485760-15728639": "https://s3/c",
        "0-5242879": "https://s3/a",
        "5242880-10485759": "https://s3/b",
    }}))
    .unwrap();
    assert_eq!(
        parts,
        Signed::Parts(vec![
            ("0-5242879".to_owned(), "https://s3/a".to_owned()),
            ("5242880-10485759".to_owned(), "https://s3/b".to_owned()),
            ("10485760-15728639".to_owned(), "https://s3/c".to_owned()),
        ])
    );
    assert!(failure(signed(&json!({"status": "complete"}))).contains("no download URL"));
    assert!(
        failure(signed(&json!({"status": "chunked", "urls": {"0-1": 7}})))
            .contains("part with no URL")
    );
}

#[test]
fn only_https_or_the_api_host_is_fetched() {
    let base = Url::parse("http://127.0.0.1:4000").unwrap();
    assert!(fetchable("https://s3.amazonaws.com/x?sig=1", &base).is_ok());
    assert!(fetchable("http://127.0.0.1:4000/mock-oss/x", &base).is_ok());
    for bad in ["http://169.254.169.254/", "file:///etc/passwd", "not a url"] {
        assert!(
            failure(fetchable(bad, &base)).contains("won't fetch"),
            "{bad}"
        );
    }
}

#[test]
fn statuses_read_as_the_gateway_needs_them() {
    assert!(matches!(
        refusal(&refused(401, None, json!({}))),
        ToolError::Unauthorized
    ));
    let text = |error: ApsError| failure::<()>(Err(refusal(&error)));
    assert_eq!(
        text(refused(
            403,
            None,
            json!({"errors": [{"status": "403", "detail": "You don't have permission to access this API"}]})
        )),
        "Autodesk refused access (403): You don't have permission to access this API"
    );
    assert_eq!(
        text(refused(
            403,
            None,
            json!({"developerMessage": "The client_id specified does not have access to the api product", "errorCode": "AUTH-001"})
        )),
        "Autodesk refused access (403): The client_id specified does not have access to the api product"
    );
    assert_eq!(
        text(refused(404, None, json!({"reason": "Object not found"}))),
        "Autodesk found nothing there (404): Object not found"
    );
    assert_eq!(
        text(refused(429, Some("30"), json!({}))),
        "Rate limited by Autodesk (429); try again in 30 seconds"
    );
    assert_eq!(
        text(refused(429, None, json!({}))),
        "Rate limited by Autodesk (429); try again later"
    );
    assert_eq!(
        text(refused(503, None, json!({}))),
        "Autodesk failed (503); try again"
    );
    assert_eq!(
        text(ApsError::Refused(ApsAnswer {
            status: 400,
            retry_after: None,
            body: b"<html>".to_vec(),
        })),
        "Autodesk returned 400: no message"
    );
    assert_eq!(
        text(ApsError::Unreachable { transient: true }),
        "Couldn't reach Autodesk; try again"
    );
}

async fn run(server: &MockServer, name: &str, args: Value) -> Result<Value, ToolError> {
    let api = AutodeskApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
    call(&api, "aps-token", name, &args).await
}

fn ok(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

async fn mount_item(server: &MockServer, version: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/data/v1/projects/{PROJECT}/items/{ITEM}")))
        .and(header("authorization", "Bearer aps-token"))
        .respond_with(ok(item_body(version)))
        .mount(server)
        .await;
}

async fn mount_signed(server: &MockServer, body: Value) {
    mount_signed_times(server, body, 1).await;
}

async fn mount_signed_times(server: &MockServer, body: Value, times: u64) {
    Mock::given(method("GET"))
        .and(path(
            "/oss/v2/buckets/wip.dm.prod/objects/parts%2Fbracket.f3d/signeds3download",
        ))
        .and(query_param("minutesExpiration", "10"))
        .and(header("authorization", "Bearer aps-token"))
        .respond_with(ok(body))
        .expect(times)
        .mount(server)
        .await;
}

fn item_args() -> Value {
    json!({"project_id": PROJECT, "item_id": ITEM})
}

#[tokio::test]
async fn hubs_list_with_the_users_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/project/v1/hubs"))
        .and(header("authorization", "Bearer aps-token"))
        .respond_with(ok(json!({"data": [{
            "type": "hubs", "id": "b.hub-2",
            "attributes": {"name": "Macro ACC", "region": "EMEA",
                           "extension": {"type": "hubs:autodesk.bim360:Account"}},
        }]})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "list_hubs", json!({})).await.unwrap(),
        json!({"hubs": [{"id": "b.hub-2", "name": "Macro ACC",
                         "type": "hubs:autodesk.bim360:Account", "region": "EMEA"}]})
    );
}

#[tokio::test]
async fn projects_follow_links_next() {
    let server = MockServer::start().await;
    let next = format!(
        "{}/project/v1/hubs/a.hub-1/projects?page%5Bnumber%5D=1",
        server.uri()
    );
    Mock::given(path("/project/v1/hubs/a.hub-1/projects"))
        .and(query_param("page[number]", "0"))
        .respond_with(ok(json!({
            "data": [{"type": "projects", "id": "a.p1", "attributes": {"name": "One"}}],
            "links": {"next": {"href": next}},
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/project/v1/hubs/a.hub-1/projects"))
        .and(query_param("page[number]", "1"))
        .respond_with(ok(json!({
            "data": [{"type": "projects", "id": "a.p2", "attributes": {"name": "Two"}}],
            "links": {"self": {"href": "x"}},
        })))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "list_projects", json!({"hub_id": "a.hub-1"}))
            .await
            .unwrap(),
        json!({"projects": [{"id": "a.p1", "name": "One"}, {"id": "a.p2", "name": "Two"}]})
    );
    server.verify().await;
}

#[tokio::test]
async fn a_project_list_that_never_ends_stops() {
    let server = MockServer::start().await;
    Mock::given(path("/project/v1/hubs/a.hub-1/projects"))
        .respond_with(ok(
            json!({"data": [], "links": {"next": {"href": "https://x/"}}}),
        ))
        .expect(20)
        .mount(&server)
        .await;
    let listed = run(&server, "list_projects", json!({"hub_id": "a.hub-1"}))
        .await
        .unwrap();
    assert_eq!(listed["truncated"], true);
    server.verify().await;
}

#[tokio::test]
async fn top_folders_then_one_page_of_a_folder() {
    let server = MockServer::start().await;
    Mock::given(path(format!(
        "/project/v1/hubs/a.hub-1/projects/{PROJECT}/topFolders"
    )))
    .respond_with(ok(json!({"data": [{
        "type": "folders", "id": "f-root",
        "attributes": {"name": "Project Files", "displayName": "Project Files"},
    }]})))
    .expect(1)
    .mount(&server)
    .await;
    // A folder id holds `:` and the like; it stays one segment.
    Mock::given(path(format!(
        "/data/v1/projects/{PROJECT}/folders/urn:adsk.wipprod:fs.folder:co.a%2Fb/contents"
    )))
    .and(query_param("page[number]", "2"))
    .and(query_param("page[limit]", "50"))
    .respond_with(ok(json!({
        "data": [item_body(fusion_design(None))["data"].clone()],
        "included": [fusion_design(None)],
        "links": {"next": {"href": "https://developer.api.autodesk.com/x?page%5Bnumber%5D=3"}},
    })))
    .expect(1)
    .mount(&server)
    .await;
    let top = run(
        &server,
        "list_folder_contents",
        json!({"hub_id": "a.hub-1", "project_id": PROJECT}),
    )
    .await
    .unwrap();
    assert_eq!(top["entries"][0]["kind"], "folder");
    assert!(top.get("next_page").is_none());
    let page = run(
        &server,
        "list_folder_contents",
        json!({"hub_id": "a.hub-1", "project_id": PROJECT,
               "folder_id": "urn:adsk.wipprod:fs.folder:co.a/b", "page": 2}),
    )
    .await
    .unwrap();
    assert_eq!(page["entries"][0]["version_number"], 3);
    assert_eq!(page["next_page"], 3);
    server.verify().await;
}

#[tokio::test]
async fn get_item_reads_the_tip() {
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    assert_eq!(
        run(&server, "get_item", item_args()).await.unwrap(),
        json!({
            "id": ITEM, "name": "Bracket", "version_id": VERSION, "version_number": 3,
            "file_type": "f3d", "size": 2048, "storage_urn": STORAGE,
        })
    );
}

#[tokio::test]
async fn a_download_url_is_signed_for_ten_minutes() {
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    mount_signed(
        &server,
        json!({"status": "complete", "url": "https://s3.example/bracket?sig=1", "size": 4096}),
    )
    .await;
    assert_eq!(
        run(&server, "get_download_url", item_args()).await.unwrap(),
        json!({
            "name": "Bracket", "file_type": "f3d", "size": 4096,
            "expires_in_minutes": 10, "url": "https://s3.example/bracket?sig=1",
        })
    );
    server.verify().await;
}

#[tokio::test]
async fn a_chunked_object_gives_its_parts_in_order() {
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    mount_signed_times(
        &server,
        json!({"status": "chunked", "urls": {"5-9": "https://s3/b", "0-4": "https://s3/a"}}),
        2,
    )
    .await;
    let result = run(&server, "get_download_url", item_args()).await.unwrap();
    assert_eq!(
        result["urls"],
        json!([{"range": "0-4", "url": "https://s3/a"}, {"range": "5-9", "url": "https://s3/b"}])
    );
    assert_eq!(result["size"], 2048);
    // Too big for download_file.
    assert!(failed(run(&server, "download_file", item_args()).await).contains("get_download_url"));
}

#[tokio::test]
async fn a_version_without_storage_has_nothing_to_download() {
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(None)).await;
    for tool in ["get_download_url", "download_file"] {
        assert!(
            failed(run(&server, tool, item_args()).await).contains("no downloadable file"),
            "{tool}"
        );
    }
}

#[tokio::test]
async fn download_fetches_the_signed_url_without_the_token() {
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    mount_signed(
        &server,
        json!({"status": "complete", "url": format!("{}/signed/bracket", server.uri()), "size": 5}),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/signed/bracket"))
        .and(header_exists("authorization"))
        .respond_with(ResponseTemplate::new(400))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/signed/bracket"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"solid".to_vec()))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "download_file", item_args()).await.unwrap(),
        json!({"name": "Bracket", "file_type": "f3d", "content": STANDARD.encode(b"solid")})
    );
    server.verify().await;
}

#[tokio::test]
async fn download_refuses_past_ten_megabytes() {
    // Said up front.
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    mount_signed(
        &server,
        json!({"status": "complete", "url": format!("{}/signed/big", server.uri()), "size": MAX_DOWNLOAD_BYTES + 1}),
    )
    .await;
    assert!(failed(run(&server, "download_file", item_args()).await).contains("10 MB limit"));
    // Found on the way.
    let server = MockServer::start().await;
    mount_item(&server, fusion_design(Some(STORAGE))).await;
    mount_signed(
        &server,
        json!({"status": "complete", "url": format!("{}/signed/big", server.uri())}),
    )
    .await;
    Mock::given(path("/signed/big"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0_u8; MAX_DOWNLOAD_BYTES + 1]))
        .mount(&server)
        .await;
    assert!(failed(run(&server, "download_file", item_args()).await).contains("get_download_url"));
}

#[tokio::test]
async fn a_stale_token_asks_for_a_refresh() {
    let server = MockServer::start().await;
    Mock::given(path("/project/v1/hubs"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"developerMessage": "The token is expired"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        run(&server, "list_hubs", json!({})).await,
        Err(ToolError::Unauthorized)
    ));
    server.verify().await;
}

#[tokio::test]
async fn refusals_and_rate_limits_are_sent_once() {
    let server = MockServer::start().await;
    Mock::given(path("/project/v1/hubs"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "12"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path(format!("/data/v1/projects/{PROJECT}/items/{ITEM}")))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_json(json!({"errors": [{"status": "403", "title": "Forbidden"}]})),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        failed(run(&server, "list_hubs", json!({})).await),
        "Rate limited by Autodesk (429); try again in 12 seconds"
    );
    assert_eq!(
        failed(run(&server, "get_item", item_args()).await),
        "Autodesk refused access (403): Forbidden"
    );
    server.verify().await;
}

#[tokio::test]
async fn a_read_autodesk_fails_is_sent_again() {
    let server = MockServer::start().await;
    Mock::given(path("/project/v1/hubs"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/project/v1/hubs"))
        .respond_with(ok(json!({"data": []})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, "list_hubs", json!({})).await.unwrap(),
        json!({"hubs": []})
    );
    server.verify().await;
}

#[tokio::test]
async fn garbage_from_autodesk_is_a_tool_error() {
    let server = MockServer::start().await;
    Mock::given(path("/project/v1/hubs"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>oops</html>"))
        .mount(&server)
        .await;
    Mock::given(path("/project/v1/hubs/h/projects"))
        .respond_with(ok(json!({"meta": {}})))
        .mount(&server)
        .await;
    assert_eq!(
        failed(run(&server, "list_hubs", json!({})).await),
        "Autodesk answered with something that isn't JSON"
    );
    assert_eq!(
        failed(run(&server, "list_projects", json!({"hub_id": "h"})).await),
        "Autodesk's answer has no data list"
    );
}

#[tokio::test]
async fn a_bad_storage_urn_is_refused_before_oss() {
    let server = MockServer::start().await;
    mount_item(
        &server,
        fusion_design(Some("urn:adsk.objects:os.object:no-slash")),
    )
    .await;
    assert!(
        failed(run(&server, "get_download_url", item_args()).await).contains("storage location")
    );
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| !request.url.path().starts_with("/oss/"))
    );
}

#[tokio::test]
async fn bad_input_never_reaches_autodesk() {
    let server = MockServer::start().await;
    assert_eq!(
        failed(run(&server, "list_projects", json!({})).await),
        "hub_id is required"
    );
    assert_eq!(
        failed(
            run(
                &server,
                "get_item",
                json!({"project_id": PROJECT, "item_id": " "})
            )
            .await
        ),
        "item_id is required"
    );
    assert!(
        failed(run(&server, "list_folder_contents", json!({"hub_id": 7})).await)
            .starts_with("Invalid arguments")
    );
    assert_eq!(
        failed(run(&server, "delete_item", json!({})).await),
        "Unknown tool"
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

/// The connector against Connect's own vendor mock, whose API-connector mode
/// serves these reads: a hub, then a design's signed download.
#[tokio::test]
async fn the_vendor_mock_serves_the_connectors_reads() {
    use connect_vendor_mock::{MockVendor, load_profile};
    let profile = load_profile(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/connect_vendor_mock/tests/fixtures/profiles/acme_drive.toml"),
    )
    .unwrap();
    let mock = MockVendor::start(profile)
        .await
        .with_client("mock-client", Some("mock-secret"));
    let redirect_uri = "https://connect.example/v1/oauth/callback";
    let authorize = Url::parse_with_params(
        &mock.authorization_url(),
        [
            ("response_type", "code"),
            ("client_id", "mock-client"),
            ("redirect_uri", redirect_uri),
            ("scope", "data:read"),
            ("state", "s"),
        ],
    )
    .unwrap();
    let redirect = Url::parse(&mock.consent(authorize.as_str(), None).await).unwrap();
    let code = redirect
        .query_pairs()
        .find(|(key, _)| key == "code")
        .unwrap()
        .1
        .into_owned();
    let grant: Value = reqwest::Client::new()
        .post(mock.token_url())
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", redirect_uri),
            ("client_id", "mock-client"),
            ("client_secret", "mock-secret"),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = grant["access_token"].as_str().unwrap();
    let api = AutodeskApi::with_base_url(Url::parse(&mock.uri()).unwrap()).unwrap();

    let hubs = call(&api, token, "list_hubs", &json!({})).await.unwrap();
    let hub = hubs["hubs"][0]["id"].as_str().unwrap();
    let projects = call(&api, token, "list_projects", &json!({"hub_id": hub}))
        .await
        .unwrap();
    let project = projects["projects"][0]["id"].as_str().unwrap();
    let top = call(
        &api,
        token,
        "list_folder_contents",
        &json!({"hub_id": hub, "project_id": project}),
    )
    .await
    .unwrap();
    let folder = top["entries"][0]["id"].as_str().unwrap();
    let contents = call(
        &api,
        token,
        "list_folder_contents",
        &json!({"hub_id": hub, "project_id": project, "folder_id": folder}),
    )
    .await
    .unwrap();
    let entry = &contents["entries"][0];
    assert_eq!(entry["kind"], "item");
    let args = json!({"project_id": project, "item_id": entry["id"]});
    let link = call(&api, token, "get_download_url", &args).await.unwrap();
    assert_eq!(link["file_type"], "f3d");
    assert!(link["url"].as_str().unwrap().starts_with(&mock.uri()));
    let file = call(&api, token, "download_file", &args).await.unwrap();
    let bytes = STANDARD.decode(file["content"].as_str().unwrap()).unwrap();
    assert_eq!(Some(bytes.len() as u64), link["size"].as_u64());
    assert!(matches!(
        call(&api, "not-a-token", "list_hubs", &json!({})).await,
        Err(ToolError::Unauthorized)
    ));
}
