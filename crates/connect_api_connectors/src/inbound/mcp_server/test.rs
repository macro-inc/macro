use base64::{Engine as _, engine::general_purpose::STANDARD};
use connect_registry::{Connector, all_apps};
use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{
        body_partial_json, body_string_contains, header as header_matcher, method, path,
        query_param, query_param_is_missing,
    },
};

use super::{ToolError, google_drive};
use crate::outbound::google_drive::GoogleDriveApi;

const TOOLS: usize = 14;
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";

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
