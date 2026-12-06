use std::{collections::HashMap, sync::Arc};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::NaiveDate;
use connect_registry::{
    Access, ApiOAuth, ApiTokenRequest, App, AppId, ClientRegistration, Connector, Status, all_apps,
};
use http_body_util::BodyExt as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{
        body_partial_json, body_string_contains, header as header_matcher, method, path,
        query_param, query_param_is_missing,
    },
};

use super::{ToolError, google_drive};
use crate::{
    AppState,
    domain::{
        GrantCipher, Service,
        oauth::{Client, OAuthService},
    },
    oauth_test::callback,
    outbound::{
        EnvelopeCipher, LocalKeyWrapper, PostgresRepository, google_drive::GoogleDriveApi,
        oauth::VendorOAuth,
    },
    router,
    test_support::TestDatabase,
};

const TOOLS: usize = 14;
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";
/// What the connector asked for before 2026-11-06.
const OLD_SCOPES: &str =
    "https://www.googleapis.com/auth/drive.readonly https://www.googleapis.com/auth/drive.file";

fn api(server: &MockServer) -> GoogleDriveApi {
    GoogleDriveApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap()
}

async fn call(server: &MockServer, name: &str, args: Value) -> Result<Value, ToolError> {
    google_drive::call(&api(server), "token", name, &args).await
}

fn failed(result: Result<Value, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        Err(ToolError::Unauthorized) => panic!("unauthorized"),
        Ok(value) => panic!("succeeded: {value}"),
    }
}

fn mock_meta(id: &str, mime_type: &str) -> Mock {
    Mock::given(method("GET"))
        .and(path(format!("/drive/v3/files/{id}")))
        .and(query_param_is_missing("alt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": id, "name": "A file", "mimeType": mime_type, "webViewLink": "https://view",
        })))
}

#[test]
fn every_api_connector_in_the_registry_has_a_server() {
    let ids: Vec<_> = all_apps()
        .unwrap()
        .iter()
        .filter(|app| app.connector == Connector::Api)
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "autodesk",
            "google_drive",
            "google_forms",
            "google_meet",
            "google_tasks",
            "highlevel",
            "slack",
            "youtube"
        ]
    );
    for id in ids {
        let server = super::Connector::of(id).unwrap_or_else(|| panic!("{id} has no server"));
        assert!(!server.tools().is_empty(), "{id} serves no tools");
    }
}

#[test]
fn every_listed_tool_is_callable() {
    let tools = google_drive::tools();
    assert_eq!(tools.len(), TOOLS);
    for tool in tools {
        assert!(google_drive::has_tool(tool["name"].as_str().unwrap()));
    }
}

#[test]
fn nothing_deletes_for_good_and_the_annotations_are_honest() {
    assert!(!google_drive::has_tool("delete_file"));
    let tools = google_drive::tools();
    let names_where = |hint: &str| -> Vec<&str> {
        tools
            .iter()
            .filter(|tool| tool["annotations"][hint] == true)
            .map(|tool| tool["name"].as_str().unwrap())
            .collect()
    };
    assert_eq!(
        names_where("destructiveHint"),
        ["edit_google_doc", "trash_file", "update_file"]
    );
    assert_eq!(
        names_where("readOnlyHint"),
        [
            "download_file_content",
            "get_file_metadata",
            "get_file_permissions",
            "list_files",
            "list_recent_files",
            "list_shared_drives",
            "read_file_content",
            "search_files",
        ]
    );
}

#[test]
fn the_catalog_asks_for_all_of_drive_and_nothing_narrower() {
    let apps = all_apps().unwrap();
    let app = apps
        .iter()
        .find(|app| app.id.as_str() == "google_drive")
        .unwrap();
    // `openid` only names the Google user, for disconnect's revoke.
    assert_eq!(app.scopes, ["openid", DRIVE_SCOPE]);
    assert_eq!(app.api.as_ref().unwrap().scopes, ["openid", DRIVE_SCOPE]);
}

#[tokio::test]
async fn search_leaves_out_trash_and_maps_fields() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files"))
        .and(query_param("q", "(name contains 'x') and trashed = false"))
        .and(query_param("includeItemsFromAllDrives", "true"))
        .and(query_param("corpora", "allDrives"))
        .and(header_matcher("authorization", "Bearer token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "nextPageToken": "next",
            "files": [{
                "id": "1", "name": "X", "mimeType": "text/plain", "size": "4",
                "webViewLink": "https://view", "owners": [{"emailAddress": "a@b.c"}],
                "parents": ["p"],
            }],
        })))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "search_files",
        json!({"query": "name contains 'x'"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(
        result,
        json!({
            "nextPageToken": "next",
            "files": [{
                "id": "1", "title": "X", "mimeType": "text/plain", "fileSize": "4",
                "viewUrl": "https://view", "owner": "a@b.c", "parentId": "p",
            }],
        })
    );
}

#[tokio::test]
async fn search_keeps_a_query_that_asks_about_trash() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("q", "trashed = true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files": []})))
        .expect(1)
        .mount(&server)
        .await;
    call(&server, "search_files", json!({"query": "trashed = true"}))
        .await
        .ok()
        .unwrap();
    assert!(failed(call(&server, "search_files", json!({"query": " "})).await).contains("empty"));
}

#[tokio::test]
async fn search_can_narrow_the_corpus_and_says_when_results_are_missing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("corpora", "user"))
        .and(query_param_is_missing("driveId"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files": []})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(query_param("corpora", "drive"))
        .and(query_param("driveId", "d1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"files": [], "incompleteSearch": true})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let query = "fullText contains 'x'";
    let result = call(
        &server,
        "search_files",
        json!({"query": query, "corpora": "user"}),
    )
    .await
    .ok()
    .unwrap();
    assert!(result.get("incompleteSearch").is_none());
    let result = call(
        &server,
        "search_files",
        json!({"query": query, "driveId": "d1"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["incompleteSearch"], true);
}

#[tokio::test]
async fn a_bad_corpus_is_refused_before_calling_google() {
    let server = MockServer::start().await;
    for args in [
        json!({"corpora": "drive"}),
        json!({"corpora": "user", "driveId": "d"}),
        json!({"corpora": "everything"}),
    ] {
        failed(call(&server, "list_files", args).await);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn list_files_enumerates_everything_without_a_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files"))
        .and(query_param("corpora", "allDrives"))
        .and(query_param("q", "trashed = false"))
        .and(query_param("pageSize", "1000"))
        .and(query_param("pageToken", "more"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "files": [{"id": "1", "name": "A"}], "nextPageToken": "again", "incompleteSearch": false,
        })))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "list_files",
        json!({"pageSize": 5000, "pageToken": "more"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["files"][0]["title"], "A");
    assert_eq!(result["nextPageToken"], "again");
    assert_eq!(result["incompleteSearch"], false);
}

#[tokio::test]
async fn list_files_defaults_to_a_hundred_and_can_include_trash() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("pageSize", "100"))
        .and(query_param_is_missing("q"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files": []})))
        .expect(1)
        .mount(&server)
        .await;
    call(&server, "list_files", json!({"includeTrashed": true}))
        .await
        .ok()
        .unwrap();
}

#[tokio::test]
async fn shared_drives_list_with_a_page_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/drives"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "drives": [{"id": "d1", "name": "Team"}], "nextPageToken": "n",
        })))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(&server, "list_shared_drives", json!(null))
        .await
        .ok()
        .unwrap();
    assert_eq!(
        result,
        json!({"drives": [{"id": "d1", "name": "Team"}], "nextPageToken": "n"})
    );
}

fn mock_batch_update(replies: Value) -> Mock {
    Mock::given(method("POST"))
        .and(path("/v1/documents/doc:batchUpdate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"replies": replies})))
}

#[tokio::test]
async fn edit_reports_what_changed_and_appends_last() {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    Mock::given(path("/v1/documents/doc:batchUpdate"))
    .and(body_partial_json(json!({"requests": [
        {"replaceAllText": {"containsText": {"text": "a", "matchCase": true}, "replaceText": "b"}},
        {"replaceAllText": {"containsText": {"text": "c", "matchCase": false}, "replaceText": ""}},
        {"insertText": {"text": "end", "endOfSegmentLocation": {}}},
    ]})))
    .respond_with(ResponseTemplate::new(200).set_body_json(json!({"replies": [
        {"replaceAllText": {"occurrencesChanged": 2}},
        {"replaceAllText": {}},
        {},
    ]})))
    .expect(1)
    .mount(&server)
    .await;
    let result = call(
        &server,
        "edit_google_doc",
        json!({
            "fileId": "doc",
            "replacements": [
                {"find": "a", "replaceWith": "b"},
                {"find": "c", "replaceWith": "", "matchCase": false},
            ],
            "appendText": "end",
        }),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["occurrencesChanged"], 2);
    assert_eq!(result["appended"], true);
    assert_eq!(
        result["replacements"],
        json!([
            {"find": "a", "occurrencesChanged": 2},
            {"find": "c", "occurrencesChanged": 0},
        ])
    );
}

#[tokio::test]
async fn an_edit_that_changed_nothing_fails() {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    mock_batch_update(json!([{"replaceAllText": {}}]))
        .expect(1)
        .mount(&server)
        .await;
    let message = failed(
        call(
            &server,
            "edit_google_doc",
            json!({"fileId": "doc", "replacements": [{"find": "nope", "replaceWith": "x"}]}),
        )
        .await,
    );
    assert!(message.contains("Nothing changed"));
}

#[tokio::test]
async fn an_append_counts_as_a_change_when_nothing_matched() {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    mock_batch_update(json!([{"replaceAllText": {}}, {}]))
        .mount(&server)
        .await;
    let result = call(
        &server,
        "edit_google_doc",
        json!({
            "fileId": "doc",
            "replacements": [{"find": "nope", "replaceWith": "x"}],
            "appendText": "end",
        }),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["occurrencesChanged"], 0);
    assert_eq!(result["appended"], true);
}

#[tokio::test]
async fn edit_refuses_what_it_cannot_do() {
    let server = MockServer::start().await;
    mock_meta("txt", "text/plain").mount(&server).await;
    assert!(
        failed(
            call(
                &server,
                "edit_google_doc",
                json!({"fileId": "txt", "appendText": "x"}),
            )
            .await
        )
        .contains("update_file")
    );
    for args in [
        json!({"fileId": "doc"}),
        json!({"fileId": "doc", "appendText": ""}),
        json!({"fileId": "doc", "replacements": [{"find": "", "replaceWith": "x"}]}),
    ] {
        failed(call(&server, "edit_google_doc", args).await);
    }
    let batch_updates = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        .count();
    assert_eq!(batch_updates, 0);
}

#[tokio::test]
async fn a_docs_failure_says_docs_not_drive() {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    Mock::given(path("/v1/documents/doc:batchUpdate"))
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({"error": {"message": "Disabled"}})),
        )
        .mount(&server)
        .await;
    let message = failed(
        call(
            &server,
            "edit_google_doc",
            json!({"fileId": "doc", "appendText": "x"}),
        )
        .await,
    );
    assert_eq!(message, "Google Docs API returned 403: Disabled");
}

#[tokio::test]
async fn update_renames_and_describes_without_touching_content() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/drive/v3/files/a"))
        .and(query_param("supportsAllDrives", "true"))
        .and(body_partial_json(json!({"name": "New", "description": ""})))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a", "name": "New"})))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "update_file",
        json!({"fileId": "a", "title": "New", "description": ""}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["title"], "New");
}

#[tokio::test]
async fn update_moves_out_of_every_old_folder() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/a"))
        .and(query_param("fields", "parents"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"parents": ["p1", "p2"]})))
        .mount(&server)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/drive/v3/files/a"))
        .and(query_param("addParents", "new"))
        .and(query_param("removeParents", "p1,p2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "update_file",
        json!({"fileId": "a", "parentId": "new"}),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn update_replaces_content_on_what_a_shortcut_points_at() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/short"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "short", "mimeType": "application/vnd.google-apps.shortcut",
            "shortcutDetails": {"targetId": "text"},
        })))
        .mount(&server)
        .await;
    mock_meta("text", "text/plain").mount(&server).await;
    Mock::given(method("PATCH"))
        .and(path("/upload/drive/v3/files/text"))
        .and(query_param("uploadType", "multipart"))
        .and(body_string_contains("Content-Type: text/csv"))
        .and(body_string_contains("a,b"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "text"})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "update_file",
        json!({"fileId": "short", "contentMimeType": "text/csv", "textContent": "a,b"}),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn update_refuses_bad_input_before_calling_google() {
    let server = MockServer::start().await;
    for args in [
        json!({"fileId": "a"}),
        json!({"fileId": "a", "title": ""}),
        json!({"fileId": "a", "textContent": "x"}),
        json!({"fileId": "a", "textContent": "x", "base64Content": "eA==", "contentMimeType": "text/plain"}),
        json!({"fileId": "a", "textContent": "x", "contentMimeType": "text/plain\r\nX: y"}),
        json!({"fileId": "a", "textContent": "x".repeat(5 * 1024 * 1024 + 1), "contentMimeType": "text/plain"}),
    ] {
        failed(call(&server, "update_file", args).await);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn trash_and_restore_only_flip_the_flag() {
    let server = MockServer::start().await;
    for trashed in [true, false] {
        Mock::given(method("PATCH"))
            .and(path("/drive/v3/files/a"))
            .and(query_param("supportsAllDrives", "true"))
            .and(body_partial_json(json!({"trashed": trashed})))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"id": "a", "trashed": trashed})),
            )
            .expect(1)
            .mount(&server)
            .await;
    }
    let result = call(&server, "trash_file", json!({"fileId": "a"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["trashed"], true);
    let result = call(&server, "restore_file", json!({"fileId": "a"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["trashed"], false);
    let methods: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| request.method.to_string())
        .collect();
    assert_eq!(methods, ["PATCH", "PATCH"]);
}

#[tokio::test]
async fn recent_files_translate_the_sort_and_cap_the_page() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(query_param("orderBy", "modifiedByMeTime desc"))
        .and(query_param("pageSize", "100"))
        .and(query_param("q", "trashed = false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"files": []})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "list_recent_files",
        json!({"orderBy": "lastModifiedByMe", "pageSize": 5000}),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn reading_a_doc_exports_markdown_with_comments() {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/doc/export"))
        .and(query_param("mimeType", "text/markdown"))
        .respond_with(ResponseTemplate::new(200).set_body_string("# Hi"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/doc/comments"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"comments": [{"content": "ok"}]})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "read_file_content",
        json!({"fileId": "doc", "includeComments": true}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["fileContent"], "# Hi");
    assert_eq!(result["truncated"], false);
    assert_eq!(result["commentThreads"][0]["content"], "ok");
}

async fn read_export(export: String) -> Value {
    let server = MockServer::start().await;
    mock_meta("doc", "application/vnd.google-apps.document")
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/doc/export"))
        .respond_with(ResponseTemplate::new(200).set_body_string(export))
        .mount(&server)
        .await;
    call(&server, "read_file_content", json!({"fileId": "doc"}))
        .await
        .ok()
        .unwrap()
}

// The export's shape as Google really sends it, seen on dev 2026-11-05.
#[tokio::test]
async fn reading_a_doc_leaves_out_the_base64_of_its_images() {
    let result = read_export(
        "# Hi\n\nBefore.  \n![][image1]After.\n\n![][image12]\n\n[image1]: <data:image/png;base64,AAAA>\n\n[image12]: <data:image/png;base64,BBBB>\n".to_owned(),
    )
    .await;
    assert_eq!(
        result["fileContent"],
        "# Hi\n\nBefore.  \n[image]After.\n\n[image]\n"
    );
    assert_eq!(result["truncated"], false);
}

#[tokio::test]
async fn an_image_cut_off_at_the_limit_does_not_count_as_truncated_text() {
    let export = format!(
        "All the text.\n\n[image1]: <data:image/png;base64,{}",
        "A".repeat(1024 * 1024)
    );
    let result = read_export(export).await;
    assert_eq!(result["fileContent"], "All the text.\n");
    assert_eq!(result["truncated"], false);
}

#[tokio::test]
async fn text_cut_off_at_the_limit_is_still_truncated() {
    let result = read_export("x".repeat(1024 * 1024 + 5)).await;
    assert_eq!(result["truncated"], true);
}

#[tokio::test]
async fn text_that_only_looks_like_an_image_stays() {
    let text = "See [image1]: not data, and ![][imageA] and [image1]: <data:x>.\n";
    let result = read_export(text.to_owned()).await;
    assert_eq!(result["fileContent"], text);
}

#[tokio::test]
async fn reading_a_sheet_says_it_only_has_the_first_sheet() {
    let server = MockServer::start().await;
    mock_meta("sheet", "application/vnd.google-apps.spreadsheet")
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/sheet/export"))
        .and(query_param("mimeType", "text/csv"))
        .respond_with(ResponseTemplate::new(200).set_body_string("a,b"))
        .mount(&server)
        .await;
    let result = call(&server, "read_file_content", json!({"fileId": "sheet"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["fileContent"], "a,b");
    assert_eq!(result["firstSheetOnly"], true);
}

#[tokio::test]
async fn reading_a_large_text_file_stops_at_the_limit() {
    let server = MockServer::start().await;
    mock_meta("big", "text/plain").mount(&server).await;
    Mock::given(path("/drive/v3/files/big"))
        .and(query_param("alt", "media"))
        .respond_with(ResponseTemplate::new(200).set_body_string("x".repeat(1024 * 1024 + 5)))
        .mount(&server)
        .await;
    let result = call(&server, "read_file_content", json!({"fileId": "big"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["truncated"], true);
    assert_eq!(result["fileContent"].as_str().unwrap().len(), 1024 * 1024);
}

fn mock_conversion_copy() -> Mock {
    Mock::given(method("POST"))
        .and(path("/drive/v3/files/pdf/copy"))
        .and(body_partial_json(json!({
            "mimeType": "application/vnd.google-apps.document",
            "parents": ["root"],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "temp"})))
}

#[tokio::test]
async fn reading_a_pdf_converts_a_copy_and_deletes_it() {
    let server = MockServer::start().await;
    mock_meta("pdf", "application/pdf").mount(&server).await;
    mock_conversion_copy().expect(1).mount(&server).await;
    Mock::given(path("/drive/v3/files/temp/export"))
        .respond_with(ResponseTemplate::new(200).set_body_string("from the pdf"))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/drive/v3/files/temp"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(&server, "read_file_content", json!({"fileId": "pdf"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["fileContent"], "from the pdf");
}

#[tokio::test]
async fn a_failed_export_still_deletes_the_temporary_copy() {
    let server = MockServer::start().await;
    mock_meta("pdf", "application/pdf").mount(&server).await;
    mock_conversion_copy().mount(&server).await;
    Mock::given(path("/drive/v3/files/temp/export"))
        .respond_with(
            ResponseTemplate::new(403).set_body_json(json!({"error": {"message": "Too big"}})),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/drive/v3/files/temp"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let message = failed(call(&server, "read_file_content", json!({"fileId": "pdf"})).await);
    assert_eq!(message, "Google Drive API returned 403: Too big");
}

#[tokio::test]
async fn reading_follows_a_shortcut() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/short"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "short", "name": "S", "mimeType": "application/vnd.google-apps.shortcut",
            "shortcutDetails": {"targetId": "text"},
        })))
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/text"))
        .and(query_param("alt", "media"))
        .respond_with(ResponseTemplate::new(200).set_body_string("target"))
        .mount(&server)
        .await;
    mock_meta("text", "text/plain").mount(&server).await;
    let result = call(&server, "read_file_content", json!({"fileId": "short"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["fileContent"], "target");
}

#[tokio::test]
async fn reading_a_folder_or_a_binary_says_what_to_do() {
    let server = MockServer::start().await;
    mock_meta("dir", "application/vnd.google-apps.folder")
        .mount(&server)
        .await;
    mock_meta("zip", "application/zip").mount(&server).await;
    assert!(
        failed(call(&server, "read_file_content", json!({"fileId": "dir"})).await)
            .contains("search_files")
    );
    assert!(
        failed(call(&server, "read_file_content", json!({"fileId": "zip"})).await)
            .contains("download_file_content")
    );
}

#[tokio::test]
async fn a_file_id_cannot_walk_to_another_path() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/..%2F..%2Fabout"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "x"})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "get_file_metadata",
        json!({"fileId": "../../about"}),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn download_returns_base64_and_refuses_past_the_limit() {
    let server = MockServer::start().await;
    mock_meta("bin", "application/zip").mount(&server).await;
    mock_meta("huge", "application/zip").mount(&server).await;
    Mock::given(path("/drive/v3/files/bin"))
        .and(query_param("alt", "media"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1_u8, 2, 3]))
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/huge"))
        .and(query_param("alt", "media"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0_u8; 10 * 1024 * 1024 + 1]))
        .mount(&server)
        .await;
    let result = call(&server, "download_file_content", json!({"fileId": "bin"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["content"], STANDARD.encode([1_u8, 2, 3]));
    assert_eq!(result["mimeType"], "application/zip");
    assert!(
        failed(call(&server, "download_file_content", json!({"fileId": "huge"})).await)
            .contains("10 MB")
    );
}

fn backend_error() -> ResponseTemplate {
    ResponseTemplate::new(503).set_body_json(json!({"error": {"message": "Backend Error"}}))
}

#[tokio::test]
async fn a_read_google_fails_is_sent_again() {
    let server = MockServer::start().await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(backend_error())
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    mock_meta("a", "application/zip")
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(query_param("alt", "media"))
        .respond_with(backend_error())
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(query_param("alt", "media"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![1_u8, 2, 3]))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(&server, "get_file_metadata", json!({"fileId": "a"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["id"], "a");
    let result = call(&server, "download_file_content", json!({"fileId": "a"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["content"], STANDARD.encode([1_u8, 2, 3]));
    server.verify().await;
}

#[tokio::test]
async fn a_write_google_fails_is_sent_once_and_says_try_again() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/drive/v3/files/a"))
        .respond_with(backend_error())
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        failed(call(&server, "trash_file", json!({"fileId": "a"})).await),
        "Google Drive API returned 503: Backend Error; try again"
    );
    server.verify().await;
}

#[tokio::test]
async fn a_refusal_is_sent_once_in_googles_words() {
    let server = MockServer::start().await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(json!({"error": {"message": "File not found: a."}})),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        failed(call(&server, "get_file_metadata", json!({"fileId": "a"})).await),
        "Google Drive API returned 404: File not found: a."
    );
    server.verify().await;
}

#[tokio::test]
async fn no_answer_says_try_again() {
    // Nothing listens on port 9 of the loopback.
    let api = GoogleDriveApi::with_base_url(Url::parse("http://127.0.0.1:9").unwrap()).unwrap();
    let result =
        google_drive::call(&api, "token", "get_file_metadata", &json!({"fileId": "a"})).await;
    assert_eq!(
        failed(result),
        "Couldn't reach the Google Drive API; try again"
    );
}

#[tokio::test]
async fn create_uploads_text_as_a_google_doc() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/upload/drive/v3/files"))
        .and(query_param("uploadType", "multipart"))
        .and(body_string_contains(
            r#""mimeType":"application/vnd.google-apps.document""#,
        ))
        .and(body_string_contains("Content-Type: text/plain"))
        .and(body_string_contains("hello"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "new", "name": "N"})))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "create_file",
        json!({"title": "N", "contentMimeType": "text/plain", "textContent": "hello"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["title"], "N");
}

#[tokio::test]
async fn create_keeps_the_type_when_conversion_is_off() {
    let server = MockServer::start().await;
    Mock::given(path("/upload/drive/v3/files"))
        .and(body_string_contains(r#""mimeType":"text/plain""#))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "new"})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "create_file",
        json!({
            "title": "N", "contentMimeType": "text/plain", "textContent": "hello",
            "disableConversionToGoogleType": true,
        }),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn create_a_folder_sends_no_content() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/drive/v3/files"))
        .and(body_partial_json(json!({
            "name": "D", "mimeType": "application/vnd.google-apps.folder", "parents": ["p"],
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "d"})))
        .expect(1)
        .mount(&server)
        .await;
    call(
        &server,
        "create_file",
        json!({
            "title": "D", "parentId": "p",
            "contentMimeType": "application/vnd.google-apps.folder",
        }),
    )
    .await
    .ok()
    .unwrap();
}

#[tokio::test]
async fn create_refuses_bad_content_before_calling_google() {
    let server = MockServer::start().await;
    for args in [
        json!({"title": "N", "textContent": "a", "base64Content": "YQ==", "contentMimeType": "text/plain"}),
        json!({"title": "N", "textContent": "a"}),
        json!({"title": "N", "base64Content": "not base64!", "contentMimeType": "text/plain"}),
        json!({"title": "N", "textContent": "a", "contentMimeType": "text/plain\r\nX: y"}),
        json!({"title": "N", "textContent": "x".repeat(5 * 1024 * 1024 + 1), "contentMimeType": "text/plain"}),
        json!({"parentId": "no title"}),
    ] {
        failed(call(&server, "create_file", args).await);
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn copy_passes_title_and_parent() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/drive/v3/files/a/copy"))
        .and(body_partial_json(
            json!({"name": "B", "parents": ["folder"]}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "b", "name": "B"})))
        .expect(1)
        .mount(&server)
        .await;
    let result = call(
        &server,
        "copy_file",
        json!({"fileId": "a", "title": "B", "parentId": "folder"}),
    )
    .await
    .ok()
    .unwrap();
    assert_eq!(result["id"], "b");
}

#[tokio::test]
async fn permissions_say_when_they_were_cut_off() {
    let server = MockServer::start().await;
    Mock::given(path("/drive/v3/files/a/permissions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "permissions": [{"id": "1", "role": "owner"}], "nextPageToken": "more",
        })))
        .mount(&server)
        .await;
    let result = call(&server, "get_file_permissions", json!({"fileId": "a"}))
        .await
        .ok()
        .unwrap();
    assert_eq!(result["permissions"][0]["role"], "owner");
    assert_eq!(result["truncated"], true);
}

async fn gateway_fixture(pool: sqlx::PgPool, vendor: &MockServer) -> (axum::Router, String) {
    let scopes = vec![DRIVE_SCOPE.to_owned()];
    let app = App {
        id: AppId::parse("google_drive").unwrap(),
        name: "Google Drive".into(),
        description: "Drive".into(),
        access: vec![Access::Mcp, Access::Api],
        connector: Connector::Api,
        mcp_url: String::new(),
        client_registration: ClientRegistration::OwnApp,
        customer_app: false,
        scopes: scopes.clone(),
        authorize_params: Default::default(),
        api: Some(ApiOAuth {
            authorization_url: format!("{}/auth", vendor.uri()),
            token_url: format!("{}/token", vendor.uri()),
            scopes,
            scope_separator: " ".into(),
            scope_param: "scope".into(),
            authorize_params: Default::default(),
            token_request: ApiTokenRequest::FormPost,
            token_response: Default::default(),
            legacy_scopes: Default::default(),
            serves_mcp: true,
            revocation_url: None,
            revocation: connect_registry::Revocation::Token,
            revokes: None,
        }),
        revocation_url: None,
        revocation: connect_registry::Revocation::Token,
        revokes: None,
        consent_revokes: None,
        api_key: None,
        org_setup: None,
        tenant: None,
        superseded_by: None,
        pipedream_app_slugs: vec![],
        status: Status::Live,
        probed: NaiveDate::from_ymd_opt(2026, 11, 5).unwrap(),
        icon_svg: None,
        refresh_token_expires_in: None,
    };
    let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([4_u8; 32])).unwrap(),
    )));
    let oauth = Arc::new(OAuthService::new(
        repository.clone(),
        cipher,
        Arc::new(VendorOAuth::new().unwrap()),
        apps,
        Url::parse("https://connect.example").unwrap(),
        HashMap::from([(
            "google_drive".into(),
            Client {
                id: "own-client".into(),
                secret: Some("own-secret".to_owned().into()),
                kind: ClientRegistration::OwnApp,
            },
        )]),
    ));
    let router = router(AppState {
        apps,
        service: Arc::new(Service::new(repository.clone())),
        oauth,
        mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: api(vendor),
        google_apis: crate::outbound::google_rest::GoogleApis::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        slack: crate::outbound::slack::SlackApi::with_base_url(Url::parse(&vendor.uri()).unwrap())
            .unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::with_base_url(
            Url::parse(&vendor.uri()).unwrap(),
        )
        .unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    });
    let key = repository
        .create_customer_with_origins("customer", &["https://customer.example".into()])
        .await
        .unwrap();
    (router, key.as_str().to_owned())
}

fn token_response(access_token: &str) -> ResponseTemplate {
    token_response_with_scope(access_token, DRIVE_SCOPE)
}

fn token_response_with_scope(access_token: &str, scope: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "access_token": access_token, "refresh_token": "refresh", "token_type": "Bearer",
        "expires_in": 3600, "scope": scope,
    }))
}

async fn connect(router: &axum::Router, key: &str) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "external_user_id": "user-a", "app_id": "google_drive",
                        "redirect_url": "https://customer.example/done",
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&body).unwrap();
    let path = Url::parse(body["connect_url"].as_str().unwrap())
        .unwrap()
        .path()
        .to_owned();
    let response = router
        .clone()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    let authorization = Url::parse(location).unwrap();
    assert_eq!(authorization.path(), "/auth");
    let state = authorization
        .query_pairs()
        .find(|(name, _)| name == "state")
        .unwrap()
        .1
        .into_owned();
    callback(router, &state, "").await;
}

async fn rpc(router: &axum::Router, key: &str, message: Value) -> (StatusCode, Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/users/user-a/mcp/google_drive")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(message.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn gateway_speaks_mcp_and_calls_drive_with_the_users_token() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    Mock::given(method("GET"))
        .and(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer drive-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a", "name": "A"})))
        .expect(1)
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;

    let (status, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(
        body["result"]["serverInfo"]["name"],
        "macro-connect-google-drive"
    );

    let (status, _) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), TOOLS);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["id"], 3);
    assert_eq!(body["result"]["isError"], false);
    assert_eq!(body["result"]["structuredContent"]["title"], "A");

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "nope"}}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32602);

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 5, "method": "resources/list"}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32601);

    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/mcp/google_drive")
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn gateway_refreshes_on_a_401_and_calls_again() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .and(body_string_contains("authorization_code"))
        .respond_with(token_response("stale"))
        .mount(&vendor)
        .await;
    Mock::given(path("/token"))
        .and(body_string_contains("refresh_token"))
        .respond_with(token_response("fresh"))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer stale"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .expect(1)
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;

    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["id"], "a");
}

/// A grant whose scopes came back as `scope`, then a tools/list and a refresh-free read.
async fn gateway_with_grant(scope: &str) -> (TestDatabase, MockServer, axum::Router, String) {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response_with_scope("drive-token", scope))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    (database, vendor, router, key)
}

async fn list_tools(router: &axum::Router, key: &str) -> (StatusCode, Value) {
    rpc(
        router,
        key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await
}

#[tokio::test]
async fn an_old_narrow_grant_needs_reauth_until_the_user_consents_again() {
    let (_database, vendor, router, key) = gateway_with_grant(OLD_SCOPES).await;
    let (status, body) = list_tools(&router, &key).await;
    assert_eq!(body["error"], "needs_reauth", "{status}");

    vendor.reset().await;
    Mock::given(path("/token"))
        .respond_with(token_response("new-token"))
        .mount(&vendor)
        .await;
    connect(&router, &key).await;
    let (status, body) = list_tools(&router, &key).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["tools"].as_array().unwrap().len(), TOOLS);
}

#[tokio::test]
async fn unticking_drive_at_consent_needs_reauth_instead_of_failing_calls() {
    let (_database, _vendor, router, key) = gateway_with_grant("openid email").await;
    let (_, body) = list_tools(&router, &key).await;
    assert_eq!(body["error"], "needs_reauth");
}

#[tokio::test]
async fn a_current_grant_passes_with_scopes_in_any_order() {
    let scope = format!("openid {DRIVE_SCOPE} email");
    let (_database, _vendor, router, key) = gateway_with_grant(&scope).await;
    let (status, _) = list_tools(&router, &key).await;
    assert_eq!(status, StatusCode::OK);
}

async fn refresh_then_check(refresh_body: Value) -> StatusCode {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .and(body_string_contains("authorization_code"))
        .respond_with(token_response("stale"))
        .mount(&vendor)
        .await;
    Mock::given(path("/token"))
        .and(body_string_contains("refresh_token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(refresh_body))
        .expect(1)
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer stale"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .and(header_matcher("authorization", "Bearer fresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
            "name": "get_file_metadata", "arguments": {"fileId": "a"},
        }}),
    )
    .await;
    assert_eq!(body["result"]["structuredContent"]["id"], "a");
    list_tools(&router, &key).await.0
}

#[tokio::test]
async fn a_refresh_keeps_a_current_grant_current() {
    let status = refresh_then_check(json!({
        "access_token": "fresh", "token_type": "Bearer", "expires_in": 3600, "scope": DRIVE_SCOPE,
    }))
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_refresh_without_a_scope_keeps_the_stored_one() {
    let status = refresh_then_check(json!({
        "access_token": "fresh", "token_type": "Bearer", "expires_in": 3600,
    }))
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gateway_without_a_connection_is_not_found() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    let (status, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
}

#[tokio::test]
async fn an_rmcp_client_can_use_the_server() {
    use rmcp::{
        ServiceExt as _,
        transport::{
            StreamableHttpClientTransport,
            streamable_http_client::StreamableHttpClientTransportConfig,
        },
    };

    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    connect(&router, &key).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });

    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(format!(
            "http://{address}/v1/users/user-a/mcp/google_drive"
        ))
        .auth_header(key),
    );
    let client = ().serve(transport).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), TOOLS);
    client.cancel().await.unwrap();
}

/// Homes with no Slack bots: recording only.
struct NoBots;

#[async_trait::async_trait]
impl crate::slack_home::Bots for NoBots {
    async fn slack_bot(
        &self,
        _: uuid::Uuid,
        _: &str,
    ) -> Result<Option<crate::domain::oauth::SlackBot>, crate::domain::Error> {
        Ok(None)
    }

    async fn forget_slack_bot(&self, _: uuid::Uuid) -> Result<(), crate::domain::Error> {
        Ok(())
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "tests read Connect's own database with runtime-checked queries"
)]
async fn recorded_calls(pool: &sqlx::PgPool) -> Vec<(String, bool)> {
    sqlx::query_as("SELECT tool, ok FROM tool_calls ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn gateway_records_each_tool_call_and_never_its_arguments() {
    let database = TestDatabase::new().await;
    let vendor = MockServer::start().await;
    Mock::given(path("/token"))
        .respond_with(token_response("drive-token"))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/a"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "a"})))
        .mount(&vendor)
        .await;
    Mock::given(path("/drive/v3/files/missing"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"error": {"message": "nope"}})),
        )
        .mount(&vendor)
        .await;
    let (router, key) = gateway_fixture(database.pool().clone(), &vendor).await;
    let homes = crate::slack_home::SlackHomes::new(
        database.pool().clone(),
        crate::outbound::slack::SlackApi::with_base_url(Url::parse(&vendor.uri()).unwrap())
            .unwrap(),
        Arc::new(NoBots),
        &Url::parse("https://connect.example/").unwrap(),
    );
    let router = router.layer(axum::Extension(homes));
    connect(&router, &key).await;

    for (id, file) in [(1, "a"), (2, "missing")] {
        let (status, body) = rpc(
            &router,
            &key,
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
                "name": "get_file_metadata", "arguments": {"fileId": file},
            }}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["result"]["isError"], file == "missing");
    }
    let (_, body) = rpc(
        &router,
        &key,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "nope"}}),
    )
    .await;
    assert_eq!(body["error"]["code"], -32602);

    let mut calls = Vec::new();
    for _ in 0..100 {
        calls = recorded_calls(database.pool()).await;
        if calls.len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(
        calls,
        [
            ("get_file_metadata".to_owned(), true),
            ("get_file_metadata".to_owned(), false)
        ]
    );
}
