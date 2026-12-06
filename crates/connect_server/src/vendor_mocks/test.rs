use std::{collections::BTreeMap, fs};

use connect_api_connectors::domain::ports::{
    Aps as _, DriveApi as _, GoogleRest as _, HighLevel as _, SlackWeb as _,
};
use connect_registry::{Status, all_apps};
use connect_vendor_mock::manifest::{Manifest, MockedApp, OWN_CLIENT_ID, OWN_CLIENT_SECRET};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::VendorMocks;

fn mocked(origin: &str, api_only: bool) -> MockedApp {
    MockedApp {
        origin: origin.to_owned(),
        mcp_url: format!("{origin}/mcp"),
        authorization_url: format!("{origin}/authorize"),
        token_url: format!("{origin}/token"),
        revocation_url: format!("{origin}/revoke"),
        api_only,
        control: format!("{origin}/__mock"),
        api_key: None,
    }
}

fn mocks(entries: &[(&str, &str, bool)]) -> VendorMocks {
    VendorMocks::from_manifest(Manifest {
        apps: entries
            .iter()
            .map(|(id, origin, api_only)| ((*id).to_owned(), mocked(origin, *api_only)))
            .collect(),
    })
    .unwrap()
}

#[test]
fn serves_only_manifest_apps_with_harness_oauth_rewrite() {
    let mocks = mocks(&[
        ("notion", "http://127.0.0.1:18181", false),
        ("github", "http://localhost:18182", false),
        ("google_drive", "http://[::1]:18183", true),
        ("slack", "http://127.0.0.1:18184", true),
        ("missing_from_registry", "http://127.0.0.1:18185", false),
    ]);
    let served = mocks.apps(all_apps().unwrap());
    assert_eq!(served.len(), 4);
    assert!(served.iter().all(|app| app.status == Status::Live));
    assert!(!served.iter().any(|app| app.id.as_str() == "linear"));

    let notion = served
        .iter()
        .find(|app| app.id.as_str() == "notion")
        .unwrap();
    assert_eq!(notion.mcp_url, "http://127.0.0.1:18181/mcp");
    assert!(notion.api.is_none());
    assert_eq!(
        notion.revocation_url.as_deref(),
        Some("http://127.0.0.1:18181/revoke")
    );

    let drive = served
        .iter()
        .find(|app| app.id.as_str() == "google_drive")
        .unwrap();
    assert!(drive.mcp_url.is_empty());
    assert_eq!(
        drive.api.as_ref().unwrap().authorization_url,
        "http://[::1]:18183/authorize"
    );
    assert_eq!(
        drive.api.as_ref().unwrap().token_url,
        "http://[::1]:18183/token"
    );
    assert_eq!(
        drive.revocation_url.as_deref(),
        Some("http://[::1]:18183/revoke")
    );
    let slack = served
        .iter()
        .find(|app| app.id.as_str() == "slack")
        .unwrap();
    assert_eq!(
        slack.api.as_ref().unwrap().token_url,
        "http://127.0.0.1:18184/token"
    );

    let clients = mocks.own_apps(served);
    for id in ["github", "google_drive", "slack"] {
        let client = clients.get(id).unwrap();
        assert_eq!(client.id, OWN_CLIENT_ID);
        assert_eq!(
            client.secret.as_deref().map(|s| s.as_str()),
            Some(OWN_CLIENT_SECRET)
        );
    }
    assert!(!clients.contains_key("notion"));
}

#[test]
fn a_key_only_apis_check_read_goes_to_its_mock() {
    let origin = "http://127.0.0.1:18187";
    let mut granola = mocked(origin, false);
    granola.api_key = Some("grn_mock".to_owned());
    let mocks = VendorMocks::from_manifest(Manifest {
        apps: BTreeMap::from([("granola".to_owned(), granola)]),
    })
    .unwrap();
    let app = &mocks.apps(all_apps().unwrap())[0];
    let api_key = app.api_key.as_ref().unwrap();
    assert_eq!(api_key.check_url, format!("{origin}/v1/notes?page_size=1"));
    assert_eq!(api_key.prefix.as_deref(), Some("grn_"));
    assert_eq!(app.mcp_url, format!("{origin}/mcp"));
    assert!(app.api.is_none());
}

#[test]
fn tenant_mock_keeps_the_registry_placeholder_for_connection_validation() {
    let origin = "http://127.0.0.1:18186";
    let mut zendesk = mocked(origin, false);
    zendesk.mcp_url = format!("{origin}/mock-tenant/mcp");
    let mocks = VendorMocks::from_manifest(Manifest {
        apps: BTreeMap::from([("zendesk".to_owned(), zendesk)]),
    })
    .unwrap();
    let app = &mocks.apps(all_apps().unwrap())[0];
    assert_eq!(app.mcp_url, format!("{origin}/{{tenant}}/mcp"));
    assert_eq!(
        app.byo_url(
            "mock-tenant",
            &format!("{origin}/mock-tenant/mcp/CONNECTION1")
        ),
        Some(format!("{origin}/mock-tenant/mcp/CONNECTION1"))
    );
}

#[test]
fn rejects_non_loopback_in_every_manifest_url_and_bad_json() {
    let valid = mocked("http://127.0.0.1:18181", false);
    assert!(super::loopback_url("https://localhost:18181/mcp").is_err());
    assert!(super::loopback_url("http://127.0.0.2:18181/mcp").is_err());
    for field in [
        "origin",
        "mcp_url",
        "authorization_url",
        "token_url",
        "revocation_url",
        "control",
    ] {
        let mut value = serde_json::to_value(&valid).unwrap();
        value[field] = "https://example.com/vendor".into();
        let app: MockedApp = serde_json::from_value(value).unwrap();
        let manifest = Manifest {
            apps: BTreeMap::from([("notion".to_owned(), app)]),
        };
        assert!(VendorMocks::from_manifest(manifest).is_err(), "{field}");
    }
    let path = std::env::temp_dir().join(format!(
        "connect-vendor-mocks-{}.json",
        uuid::Uuid::new_v4()
    ));
    let valid_manifest = Manifest {
        apps: BTreeMap::from([("notion".to_owned(), valid)]),
    };
    fs::write(&path, serde_json::to_vec(&valid_manifest).unwrap()).unwrap();
    assert_eq!(
        VendorMocks::load(&path)
            .unwrap()
            .apps(all_apps().unwrap())
            .len(),
        1
    );
    fs::write(&path, "{bad json").unwrap();
    assert!(VendorMocks::load(&path).is_err());
    fs::remove_file(path).unwrap();
    assert!(VendorMocks::load(std::path::Path::new("/missing-connect-vendor-mocks.json")).is_err());
}

#[test]
fn mock_mode_rejects_kms_remote_public_url_and_preview() {
    let local = Url::parse("http://localhost:8080/").unwrap();
    let remote = Url::parse("https://connect.example/").unwrap();
    assert!(crate::config::validate_mock_mode(Some("key"), &local, None).is_err());
    assert!(crate::config::validate_mock_mode(None, &remote, None).is_err());
    assert!(crate::config::validate_mock_mode(None, &local, Some("notion")).is_err());
    assert!(crate::config::validate_mock_mode(None, &local, None).is_ok());
}

#[tokio::test]
async fn api_clients_use_each_connectors_mock_origin() {
    let drive = MockServer::start().await;
    let forms = MockServer::start().await;
    let tasks = MockServer::start().await;
    let meet = MockServer::start().await;
    let youtube = MockServer::start().await;
    let slack = MockServer::start().await;
    let autodesk = MockServer::start().await;
    let highlevel = MockServer::start().await;
    let mocks = mocks(&[
        ("google_drive", &drive.uri(), true),
        ("google_forms", &forms.uri(), true),
        ("google_tasks", &tasks.uri(), true),
        ("google_meet", &meet.uri(), true),
        ("youtube", &youtube.uri(), true),
        ("slack", &slack.uri(), true),
        ("autodesk", &autodesk.uri(), true),
        ("highlevel", &highlevel.uri(), true),
    ]);
    for (server, route, calls) in [
        (&drive, "/drive/v3/files", 1),
        (&drive, "/v1/documents/doc:batchUpdate", 1),
        (&forms, "/v1/forms/form", 1),
        // Forms lists its forms through Drive, with the Forms mock's token.
        (&forms, "/drive/v3/files", 1),
        (&tasks, "/tasks/v1/users/@me/lists", 1),
        (&meet, "/v2/spaces", 1),
        (&youtube, "/youtube/v3/channels", 1),
        (&youtube, "/v2/reports", 1),
        (&slack, "/api/auth.test", 1),
        (&autodesk, "/project/v1/hubs", 1),
        (&highlevel, "/locations/loc1", 1),
    ] {
        Mock::given(method(
            if route.contains("batchUpdate") || route.contains("auth.test") {
                "POST"
            } else {
                "GET"
            },
        ))
        .and(path(route))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(calls)
        .mount(server)
        .await;
    }
    let (drive_client, google, slack_client, autodesk_client, highlevel_client) =
        mocks.api_clients().unwrap();
    drive_client
        .get_json("token", &["files"], &[])
        .await
        .unwrap();
    drive_client
        .docs_batch_update("token", "doc", &serde_json::json!({}))
        .await
        .unwrap();
    google
        .drive
        .get_json("token", &["files"], &[])
        .await
        .unwrap();
    google
        .forms
        .get_json("token", &["forms", "form"], &[])
        .await
        .unwrap();
    google
        .tasks
        .get_json("token", &["users", "@me", "lists"], &[])
        .await
        .unwrap();
    google
        .meet
        .get_json("token", &["spaces"], &[])
        .await
        .unwrap();
    google
        .youtube
        .get_json("token", &["channels"], &[])
        .await
        .unwrap();
    google
        .youtube_analytics
        .get_json("token", &["reports"], &[])
        .await
        .unwrap();
    slack_client.call("token", "auth.test", &[]).await.unwrap();
    autodesk_client
        .get("token", &["project", "v1", "hubs"], &[])
        .await
        .unwrap();
    highlevel_client
        .get("token", &["locations", "loc1"], &[])
        .await
        .unwrap();
    for server in [
        &drive, &forms, &tasks, &meet, &youtube, &slack, &autodesk, &highlevel,
    ] {
        server.verify().await;
    }
}

#[tokio::test]
async fn forms_lists_through_drive_on_its_own_mock() {
    let forms = MockServer::start().await;
    let mocks = mocks(&[("google_forms", &forms.uri(), true)]);
    Mock::given(method("GET"))
        .and(path("/drive/v3/files"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .expect(1)
        .mount(&forms)
        .await;
    let (_, google, ..) = mocks.api_clients().unwrap();
    google
        .drive
        .get_json("token", &["files"], &[])
        .await
        .unwrap();
    forms.verify().await;
}
