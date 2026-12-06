//! API-connector mode: the Drive and Docs endpoints Connect's `google_drive`
//! connector calls, at the paths it calls them.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use connect_vendor_mock::{MockVendor, load_profile, profiles_dir};
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, REDIRECT_URI, authorization_url_with, http, query, str_field, token,
    vendor_with_app,
};

const FIELDS: &str = "id,name,mimeType,trashed,parents,webViewLink";

/// The mock and an access token, through the flow Connect's API connector
/// takes: no PKCE, the secret in the form.
async fn drive() -> (MockVendor, String) {
    let mock = vendor_with_app("acme_drive").await;
    let access_token = connected(&mock, "https://www.googleapis.com/auth/drive").await;
    (mock, access_token)
}

/// An access token for `scope`, by the API connector's flow.
async fn connected(mock: &MockVendor, scope: &str) -> String {
    let url = authorization_url_with(
        mock,
        &[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("scope", scope),
            ("state", "mock-state"),
        ],
    );
    let code = query(&mock.consent(&url, None).await, "code").unwrap();
    let response = token(
        mock,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
        ],
    )
    .await;
    let body: Value = response.json().await.unwrap();
    str_field(&body, "access_token").to_owned()
}

fn call(mock: &MockVendor, token: &str, method: Method, path: &str) -> reqwest::RequestBuilder {
    http()
        .request(method, format!("{}{path}", mock.mcp_url()))
        .bearer_auth(token)
}

async fn get(mock: &MockVendor, token: &str, path: &str) -> Value {
    let response = call(mock, token, Method::GET, path).send().await.unwrap();
    assert_eq!(response.status(), 200, "{path}");
    response.json().await.unwrap()
}

/// `files.list` with a query, encoded as Connect's client encodes it.
async fn search(mock: &MockVendor, token: &str, q: &str) -> Value {
    let url =
        url::Url::parse_with_params("http://mock.invalid/drive/v3/files", [("q", q)]).unwrap();
    get(
        mock,
        token,
        &format!("/drive/v3/files?{}", url.query().unwrap()),
    )
    .await
}

fn names(page: &Value) -> Vec<&str> {
    page["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| str_field(file, "name"))
        .collect()
}

#[tokio::test]
async fn the_api_needs_a_working_token() {
    let (mock, token) = drive().await;
    let anonymous = http()
        .get(format!("{}/drive/v3/files", mock.uri()))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
    let body: Value = anonymous.json().await.unwrap();
    assert_eq!(body["error"]["message"], "Invalid Credentials");

    mock.advance(std::time::Duration::from_secs(3599));
    let expired = call(&mock, &token, Method::GET, "/drive/v3/files")
        .send()
        .await
        .unwrap();
    assert_eq!(expired.status(), 401);
    assert_eq!(mock.recorded().api_calls, 0);
}

#[tokio::test]
async fn files_list_pages_and_filters() {
    let (mock, token) = drive().await;

    let all = get(
        &mock,
        &token,
        &format!("/drive/v3/files?fields=files({FIELDS})&q=trashed%20%3D%20false"),
    )
    .await;
    assert_eq!(
        names(&all),
        ["Mock launch plan", "Mock folder", "mock-notes.txt"]
    );
    assert!(all.get("nextPageToken").is_none());

    let first = get(&mock, &token, "/drive/v3/files?pageSize=2").await;
    assert_eq!(names(&first).len(), 2);
    let next = str_field(&first, "nextPageToken");
    let second = get(
        &mock,
        &token,
        &format!("/drive/v3/files?pageSize=2&pageToken={next}"),
    )
    .await;
    assert_eq!(names(&second), ["mock-notes.txt"]);
    assert!(second.get("nextPageToken").is_none());

    // Connect's search_files: the user's query, and trashed = false.
    let found = search(&mock, &token, "(name contains 'PLAN') and trashed = false").await;
    assert_eq!(names(&found), ["Mock launch plan"]);

    for (q, expected) in [
        ("fullText contains 'plain text'", vec!["mock-notes.txt"]),
        ("'mock-folder-1' in parents", vec!["Mock launch plan"]),
        (
            "mimeType = 'application/vnd.google-apps.folder'",
            vec!["Mock folder"],
        ),
        ("trashed = true", vec![]),
    ] {
        let page = search(&mock, &token, q).await;
        assert_eq!(names(&page), expected, "{q}");
    }

    let drives = get(&mock, &token, "/drive/v3/drives?pageSize=100").await;
    assert_eq!(drives["drives"][0]["id"], "mock-drive-1");
}

#[tokio::test]
async fn a_file_has_metadata_content_and_an_export() {
    let (mock, token) = drive().await;

    let text = get(
        &mock,
        &token,
        "/drive/v3/files/mock-text-1?supportsAllDrives=true",
    )
    .await;
    assert_eq!(text["name"], "mock-notes.txt");
    assert_eq!(text["mimeType"], "text/plain");
    assert_eq!(text["size"], "28");
    assert_eq!(text["owners"][0]["emailAddress"], "owner@example.com");
    assert_eq!(text["parents"], json!(["root"]));
    assert_eq!(
        text["webViewLink"],
        format!("{}/file/d/mock-text-1/view", mock.uri())
    );

    let media = call(
        &mock,
        &token,
        Method::GET,
        "/drive/v3/files/mock-text-1?alt=media",
    )
    .send()
    .await
    .unwrap();
    assert_eq!(media.headers()["content-type"], "text/plain");
    assert_eq!(media.text().await.unwrap(), "Synthetic plain text notes.\n");
    let revision = call(
        &mock,
        &token,
        Method::GET,
        "/drive/v3/files/mock-text-1/revisions/1?alt=media",
    )
    .send()
    .await
    .unwrap();
    assert_eq!(revision.status(), 200);

    // A Google Doc has no bytes to download and no size; it exports.
    let doc = get(&mock, &token, "/drive/v3/files/mock-doc-1").await;
    assert_eq!(doc["mimeType"], "application/vnd.google-apps.document");
    assert!(doc.get("size").is_none());
    let exported = call(
        &mock,
        &token,
        Method::GET,
        "/drive/v3/files/mock-doc-1/export?mimeType=text%2Fmarkdown",
    )
    .send()
    .await
    .unwrap();
    assert_eq!(exported.status(), 200);
    assert_eq!(exported.headers()["content-type"], "text/markdown");
    assert!(
        exported
            .text()
            .await
            .unwrap()
            .contains("Synthetic document content.")
    );

    for (path, status, reason) in [
        (
            "/drive/v3/files/mock-doc-1?alt=media",
            403,
            "fileNotDownloadable",
        ),
        (
            "/drive/v3/files/mock-text-1/export?mimeType=text%2Fplain",
            403,
            "fileNotExportable",
        ),
        ("/drive/v3/files/mock-absent", 404, "notFound"),
        ("/drive/v3/about", 404, "notFound"),
    ] {
        let response = call(&mock, &token, Method::GET, path).send().await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], status);
        assert_eq!(body["error"]["errors"][0]["reason"], reason, "{path}");
        assert!(body["error"]["message"].is_string());
    }

    let comments = get(
        &mock,
        &token,
        "/drive/v3/files/mock-doc-1/comments?pageSize=100",
    )
    .await;
    assert_eq!(comments["comments"], json!([]));
    let permissions = get(&mock, &token, "/drive/v3/files/mock-doc-1/permissions").await;
    assert_eq!(permissions["permissions"][0]["role"], "owner");
}

#[tokio::test]
async fn files_are_created_updated_trashed_copied_and_deleted() {
    let (mock, token) = drive().await;

    let created: Value = call(&mock, &token, Method::POST, "/drive/v3/files")
        .json(&json!({"name": "Mock folder two", "mimeType": "application/vnd.google-apps.folder"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = str_field(&created, "id").to_owned();
    assert_eq!(created["parents"], json!(["root"]));

    // Rename and move, as Connect's update_file does.
    let moved: Value = call(
        &mock,
        &token,
        Method::PATCH,
        &format!("/drive/v3/files/{id}?addParents=mock-folder-1&removeParents=root"),
    )
    .json(&json!({"name": "Mock folder renamed"}))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(moved["name"], "Mock folder renamed");
    assert_eq!(moved["parents"], json!(["mock-folder-1"]));

    let trashed: Value = call(
        &mock,
        &token,
        Method::PATCH,
        &format!("/drive/v3/files/{id}"),
    )
    .json(&json!({"trashed": true}))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(trashed["trashed"], true);
    let listed = get(&mock, &token, "/drive/v3/files?q=trashed%20%3D%20false").await;
    assert!(!names(&listed).contains(&"Mock folder renamed"));

    // The copy Connect converts for reading: another type, in the root.
    let copy: Value = call(
        &mock,
        &token,
        Method::POST,
        "/drive/v3/files/mock-text-1/copy",
    )
    .json(&json!({
        "name": "Macro Connect temporary copy",
        "mimeType": "application/vnd.google-apps.document",
        "parents": ["root"],
    }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    let copy_id = str_field(&copy, "id").to_owned();
    assert_eq!(copy["mimeType"], "application/vnd.google-apps.document");
    let exported = call(
        &mock,
        &token,
        Method::GET,
        &format!("/drive/v3/files/{copy_id}/export?mimeType=text%2Fplain"),
    )
    .send()
    .await
    .unwrap();
    assert_eq!(
        exported.text().await.unwrap(),
        "Synthetic plain text notes.\n"
    );

    let deleted = call(
        &mock,
        &token,
        Method::DELETE,
        &format!("/drive/v3/files/{copy_id}"),
    )
    .send()
    .await
    .unwrap();
    assert_eq!(deleted.status(), 204);
    let gone = call(
        &mock,
        &token,
        Method::DELETE,
        &format!("/drive/v3/files/{copy_id}"),
    )
    .send()
    .await
    .unwrap();
    assert_eq!(gone.status(), 404);
}

fn multipart(metadata: &Value, content_type: &str, content: &str) -> (String, String) {
    let boundary = "connect-mockboundary";
    let body = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: {content_type}\r\n\r\n{content}\r\n--{boundary}--\r\n"
    );
    (format!("multipart/related; boundary={boundary}"), body)
}

#[tokio::test]
async fn content_uploads_as_multipart_related() {
    let (mock, token) = drive().await;

    let (content_type, body) = multipart(
        &json!({"name": "mock-upload.txt", "mimeType": "text/plain"}),
        "text/plain",
        "first line\r\nsecond line",
    );
    let created: Value = call(
        &mock,
        &token,
        Method::POST,
        "/upload/drive/v3/files?uploadType=multipart",
    )
    .header("content-type", content_type)
    .body(body)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    let id = str_field(&created, "id").to_owned();
    assert_eq!(created["name"], "mock-upload.txt");
    assert_eq!(created["size"], "23");

    let (content_type, body) = multipart(&json!({}), "text/plain", "replaced");
    let updated = call(
        &mock,
        &token,
        Method::PATCH,
        &format!("/upload/drive/v3/files/{id}?uploadType=multipart"),
    )
    .header("content-type", content_type)
    .body(body)
    .send()
    .await
    .unwrap();
    assert_eq!(updated.status(), 200);
    let media = call(
        &mock,
        &token,
        Method::GET,
        &format!("/drive/v3/files/{id}?alt=media"),
    )
    .send()
    .await
    .unwrap();
    assert_eq!(media.text().await.unwrap(), "replaced");

    let malformed = call(
        &mock,
        &token,
        Method::POST,
        "/upload/drive/v3/files?uploadType=multipart",
    )
    .header("content-type", "multipart/related; boundary=absent")
    .body("no parts")
    .send()
    .await
    .unwrap();
    assert_eq!(malformed.status(), 400);
}

#[tokio::test]
async fn docs_batch_update_replaces_and_appends() {
    let (mock, token) = drive().await;
    // Connect's URL encoder leaves the colon; a stricter one would not.
    for (path, find) in [
        ("/v1/documents/mock-doc-1:batchUpdate", "Synthetic"),
        ("/v1/documents/mock-doc-1%3AbatchUpdate", "Edited"),
    ] {
        let response = call(&mock, &token, Method::POST, path)
            .json(&json!({"requests": [
                {"replaceAllText": {
                    "containsText": {"text": find, "matchCase": true},
                    "replaceText": "Edited",
                }},
                {"replaceAllText": {
                    "containsText": {"text": "absent words", "matchCase": true},
                    "replaceText": "x",
                }},
                {"insertText": {"text": "Appended.\n", "endOfSegmentLocation": {}}},
            ]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200, "{path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["documentId"], "mock-doc-1");
        assert_eq!(
            body["replies"][0]["replaceAllText"]["occurrencesChanged"],
            1
        );
        // Docs leaves the count out when nothing matched.
        assert_eq!(body["replies"][1], json!({"replaceAllText": {}}));
        assert_eq!(body["replies"][2], json!({}));
    }
    let exported = call(
        &mock,
        &token,
        Method::GET,
        "/drive/v3/files/mock-doc-1/export?mimeType=text%2Fplain",
    )
    .send()
    .await
    .unwrap();
    assert_eq!(
        exported.text().await.unwrap(),
        "Mock launch plan\n\nEdited document content.\nAppended.\nAppended.\n"
    );

    let not_a_doc = call(
        &mock,
        &token,
        Method::POST,
        "/v1/documents/mock-text-1:batchUpdate",
    )
    .json(&json!({"requests": []}))
    .send()
    .await
    .unwrap();
    assert_eq!(not_a_doc.status(), 404);
}

#[tokio::test]
async fn the_api_is_rate_limited_like_the_mcp_endpoint() {
    let (mock, token) = drive().await;
    for _ in 0..50 {
        get(&mock, &token, "/drive/v3/files").await;
    }
    let limited = call(&mock, &token, Method::GET, "/drive/v3/files")
        .send()
        .await
        .unwrap();
    assert_eq!(limited.status(), 429);
    let body: Value = limited.json().await.unwrap();
    assert_eq!(body["error"]["message"], "User Rate Limit Exceeded");

    mock.advance(std::time::Duration::from_secs(60));
    get(&mock, &token, "/drive/v3/files").await;
    let recorded = mock.recorded();
    assert_eq!(recorded.api_calls, 51);
    assert_eq!(recorded.rate_limited, 1);
}

/// The `autodesk` connector's reads: a hub down to a design's signed
/// download, which is fetched without the token.
#[tokio::test]
async fn autodesk_reads_lead_to_a_signed_download() {
    let (mock, token) = drive().await;
    let hubs = get(&mock, &token, "/project/v1/hubs").await;
    let hub = str_field(&hubs["data"][0], "id").to_owned();
    assert_eq!(
        hubs["data"][0]["attributes"]["extension"]["type"],
        "hubs:autodesk.fusion360:Hub"
    );
    let projects = get(
        &mock,
        &token,
        &format!("/project/v1/hubs/{hub}/projects?page%5Bnumber%5D=0"),
    )
    .await;
    let project = str_field(&projects["data"][0], "id").to_owned();
    let top = get(
        &mock,
        &token,
        &format!("/project/v1/hubs/{hub}/projects/{project}/topFolders"),
    )
    .await;
    let folder = str_field(&top["data"][0], "id").to_owned();
    let contents = get(
        &mock,
        &token,
        &format!("/data/v1/projects/{project}/folders/{folder}/contents?page%5Bnumber%5D=0&page%5Blimit%5D=50"),
    )
    .await;
    let item = str_field(&contents["data"][0], "id").to_owned();
    assert_eq!(contents["included"][0]["attributes"]["versionNumber"], 1);
    let detail = get(
        &mock,
        &token,
        &format!("/data/v1/projects/{project}/items/{item}"),
    )
    .await;
    let storage = str_field(
        &detail["included"][0]["relationships"]["storage"]["data"],
        "id",
    );
    let (bucket, object) = storage
        .strip_prefix("urn:adsk.objects:os.object:")
        .and_then(|rest| rest.split_once('/'))
        .unwrap();
    let signed = get(
        &mock,
        &token,
        &format!("/oss/v2/buckets/{bucket}/objects/{object}/signeds3download?minutesExpiration=10"),
    )
    .await;
    assert_eq!(signed["status"], "complete");
    let download = http().get(str_field(&signed, "url")).send().await.unwrap();
    assert_eq!(download.status(), 200);
    assert_eq!(
        download.bytes().await.unwrap().len() as u64,
        signed["size"].as_u64().unwrap()
    );

    let missing = call(&mock, &token, Method::GET, "/data/v1/projects/x/items/y")
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
    let expired = http()
        .get(format!("{}/project/v1/hubs", mock.uri()))
        .send()
        .await
        .unwrap();
    assert_eq!(expired.status(), 401);
}

/// HighLevel's access token is a JWT naming its sub-account, and the
/// connector's `list_locations` reads that sub-account.
#[tokio::test]
async fn a_highlevel_token_names_the_sub_account_it_reads() {
    let profile = load_profile(&profiles_dir().join("highlevel.toml")).unwrap();
    let mock = MockVendor::start(profile)
        .await
        .with_client(CLIENT_ID, Some(CLIENT_SECRET));
    let token = connected(&mock, "locations.readonly").await;
    let segments: Vec<&str> = token.split('.').collect();
    assert_eq!(segments.len(), 3, "a JWT: header, payload, signature");
    let payload: Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(segments[1]).unwrap()).unwrap();
    assert_eq!(payload["authClass"], "Location");
    assert_eq!(payload["oauthMeta"]["client"], "mock-app-1");
    let location_id = payload["authClassId"].as_str().unwrap();

    let location = get(&mock, &token, &format!("/locations/{location_id}")).await;
    assert_eq!(
        location,
        json!({"location": {"id": location_id, "name": "Mock sub-account", "timezone": "UTC"}})
    );
    assert_eq!(mock.recorded().api_calls, 1);

    let anonymous = http()
        .get(format!("{}/locations/{location_id}", mock.uri()))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);
}
