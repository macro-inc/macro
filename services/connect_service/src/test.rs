use super::*;
use crate::domain::Repository as _;
use crate::test_support::TestDatabase;
use axum::{body::Body, http::Request};
use http_body_util::BodyExt as _;
use std::collections::HashSet;
use tower::ServiceExt as _;

fn test_router(apps: &'static [App]) -> Router {
    test_router_with_url(apps, "http://localhost:8080")
}

fn test_router_with_url(apps: &'static [App], public_url: &str) -> Router {
    use crate::outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let pool = PgPoolOptions::new()
        .connect_lazy("postgres://localhost/connect_test")
        .unwrap();
    let wrapper = Arc::new(LocalKeyWrapper::from_base64(&STANDARD.encode([7_u8; 32])).unwrap());
    let repository = Arc::new(PostgresRepository::new(pool));
    let cipher = Arc::new(EnvelopeCipher::new(wrapper));
    let service = Arc::new(Service::new(repository.clone()));
    let oauth = Arc::new(domain::oauth::OAuthService::new(
        repository,
        cipher,
        Arc::new(outbound::oauth::VendorOAuth::new().unwrap()),
        apps,
        url::Url::parse(public_url).unwrap(),
        HashMap::new(),
    ));
    router(AppState {
        apps,
        service,
        oauth,
        mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: crate::outbound::slack::SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    })
}

#[test]
fn preview_serves_only_named_pending_apps_as_live() {
    let apps = all_apps().unwrap();
    let status = |apps: &[App], id: &str| {
        apps.iter()
            .find(|app| app.id.as_str() == id)
            .unwrap()
            .status
    };
    assert_eq!(status(apps, "dialpad"), Status::Pending);

    assert!(std::ptr::eq(apply_preview(apps, None).unwrap(), apps));
    assert!(std::ptr::eq(apply_preview(apps, Some(" ")).unwrap(), apps));

    let previewed = apply_preview(apps, Some("dialpad, figma")).unwrap();
    assert_eq!(status(previewed, "dialpad"), Status::Live);
    assert_eq!(status(previewed, "figma"), Status::Live);
    assert_eq!(status(previewed, "canva"), Status::Pending);
    assert_eq!(status(apps, "dialpad"), Status::Pending);

    assert!(apply_preview(apps, Some("dialpad,nope")).is_err());
    assert!(apply_preview(apps, Some("sentry")).is_err());
}

#[test]
fn only_live_own_apps_require_credentials() {
    let apps = all_apps().unwrap();
    let mut github = apps
        .iter()
        .find(|app| app.id.as_str() == "github")
        .unwrap()
        .clone();
    github.status = Status::Pending;
    assert!(
        load_own_apps(std::slice::from_ref(&github), |_| None)
            .unwrap()
            .is_empty()
    );

    github.status = Status::Live;
    let live = [github];
    assert!(load_own_apps(&live, |_| None).is_err());
    assert!(
        load_own_apps(&live, |key| {
            (key == "GITHUB_CLIENT_ID").then(|| "client".to_owned())
        })
        .is_err()
    );
    let clients = load_own_apps(&live, |key| match key {
        "GITHUB_CLIENT_ID" => Some("client".to_owned()),
        "GITHUB_CLIENT_SECRET" => Some("secret".to_owned()),
        _ => None,
    })
    .unwrap();
    assert_eq!(clients.len(), 1);
    assert!(clients.contains_key("github"));
}

#[test]
fn retired_own_app_clients_load_beside_the_current_one() {
    let apps = all_apps().unwrap();
    let docs = [apps
        .iter()
        .find(|app| app.id.as_str() == "google_docs")
        .unwrap()
        .clone()];
    let lookup = |retired: &'static str| {
        move |key: &str| match key {
            "GOOGLE_DOCS_CLIENT_ID" => Some("drive-client".to_owned()),
            "GOOGLE_DOCS_CLIENT_SECRET" => Some("drive-secret".to_owned()),
            "GOOGLE_DOCS_RETIRED_CLIENTS" => Some(retired.to_owned()),
            _ => None,
        }
    };
    assert!(load_retired_own_apps(&docs, |_| None).unwrap().is_empty());
    let retired = load_retired_own_apps(
        &docs,
        lookup(r#"[{"id":"old-client","secret":"old-secret"}]"#),
    )
    .unwrap();
    let clients = &retired["google_docs"];
    assert_eq!(clients.len(), 1);
    assert_eq!(clients[0].id, "old-client");
    assert_eq!(
        clients[0].secret.as_deref().map(String::as_str),
        Some("old-secret")
    );
    for bad in [
        "not json",
        r#"[{"id":"","secret":"s"}]"#,
        r#"[{"id":"old-client","secret":""}]"#,
        r#"[{"id":"drive-client","secret":"s"}]"#,
        r#"[{"id":"old-client"}]"#,
    ] {
        assert!(load_retired_own_apps(&docs, lookup(bad)).is_err(), "{bad}");
    }
}

#[test]
fn public_url_requires_host_root() {
    assert!(parse_public_url("https://connect.dev.macro.com").is_ok());
    assert!(parse_public_url("http://localhost:8080").is_ok());
    assert!(parse_public_url("https://connect.dev.macro.com/connect").is_err());
    assert!(parse_public_url("https://connect.dev.macro.com?bad=1").is_err());
}

#[tokio::test]
async fn root_serves_health() {
    let response = test_router(all_apps().unwrap())
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn serves_public_pages_for_vendor_reviews() {
    for (path, needle) in [
        ("/", "Macro Connect connects AI products"),
        ("/privacy", "Limited Use requirements"),
        ("/terms", "Coparse, Inc. dba Macro"),
        ("/slack", "Macro Connect for Slack"),
        ("/support", "You don't need an account"),
    ] {
        let response = test_router(all_apps().unwrap())
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8",
            "{path}"
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains(needle), "{path}");
    }
}

#[tokio::test]
async fn catalog_icon_url_uses_root() {
    let response = test_router_with_url(all_apps().unwrap(), "http://localhost:8080")
        .oneshot(
            Request::builder()
                .uri("/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    let notion = entries
        .iter()
        .find(|entry| entry["id"] == "notion")
        .unwrap();
    assert!(
        notion["icon_url"]
            .as_str()
            .unwrap()
            .starts_with("/v1/catalog/notion/icon.svg?v=")
    );
}

#[tokio::test]
async fn catalog_only_exposes_live_apps_with_public_fields() {
    let apps = all_apps().unwrap();
    let response = test_router(apps)
        .oneshot(
            Request::builder()
                .uri("/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    // A superseded app is left out of listings.
    let live_count = apps
        .iter()
        .filter(|app| app.status == Status::Live && app.superseded_by.is_none())
        .count();
    assert_eq!(entries.len(), live_count);
    for entry in &entries {
        let id = entry["id"].as_str().unwrap();
        let app = apps.iter().find(|app| app.id.as_str() == id).unwrap();
        assert_eq!(app.status, Status::Live);
        assert_eq!(entry["name"], app.name);
        assert_eq!(entry["description"], app.description);
        assert!(entry["access"].is_array());
        assert_eq!(
            entry["oauth_client"],
            match app.client_registration {
                ClientRegistration::OwnApp => serde_json::json!("managed_oauth_app"),
                ClientRegistration::Cimd | ClientRegistration::Dcr => serde_json::json!("dcr"),
                ClientRegistration::ApiKey | ClientRegistration::CustomerApp => {
                    serde_json::Value::Null
                }
            }
        );
        assert_eq!(entry["mcp_url"], app.mcp_url);
        assert_eq!(
            entry["connector"],
            match app.connector {
                Connector::VendorMcp => "vendor_mcp",
                Connector::Api => "api",
            }
        );
        assert_eq!(
            entry["pipedream_app_slugs"],
            serde_json::json!(app.pipedream_app_slugs)
        );
        if app.icon_svg.is_some() {
            let icon_url = entry["icon_url"].as_str().unwrap();
            assert!(icon_url.starts_with(&format!("/v1/catalog/{id}/icon.svg?v=")));
        } else {
            assert!(entry["icon_url"].is_null());
        }
        assert_eq!(
            entry.as_object().unwrap().len(),
            usize::from(app.client_registration != ClientRegistration::ApiKey)
                + usize::from(app.org_setup.is_some())
                + usize::from(app.access.contains(&Access::Api))
                + 14
        );
        assert_eq!(
            entry["api_auth"],
            match (app.access.contains(&Access::Api), app.api_key.is_some()) {
                (false, _) => serde_json::Value::Null,
                (true, true) => serde_json::json!("api_key"),
                (true, false) => serde_json::json!("oauth"),
            }
        );
    }
}

async fn get_json(apps: &'static [App], uri: &str) -> (StatusCode, serde_json::Value) {
    let response = test_router(apps)
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

fn ids(entries: &serde_json::Value) -> HashSet<String> {
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The listed apps `keep` takes: a superseded one is never listed.
fn registry_ids(apps: &[App], keep: impl Fn(&App) -> bool) -> HashSet<String> {
    apps.iter()
        .filter(|app| app.superseded_by.is_none() && keep(app))
        .map(|app| app.id.as_str().to_owned())
        .collect()
}

#[tokio::test]
async fn catalog_filters_select_from_the_whole_registry() {
    let apps = all_apps().unwrap();
    let (_, default) = get_json(apps, "/v1/catalog").await;
    assert_eq!(
        ids(&default),
        registry_ids(apps, |app| app.status == Status::Live)
    );
    let (_, all) = get_json(apps, "/v1/catalog?status=all").await;
    assert_eq!(ids(&all), registry_ids(apps, |_| true));
    let (_, pending) = get_json(apps, "/v1/catalog?status=pending").await;
    assert_eq!(
        ids(&pending),
        registry_ids(apps, |app| app.status == Status::Pending)
    );
    let (_, cimd) = get_json(apps, "/v1/catalog?status=all&client_registration=cimd").await;
    assert_eq!(
        ids(&cimd),
        registry_ids(apps, |app| {
            app.client_registration == ClientRegistration::Cimd
        })
    );
    let (_, api) = get_json(apps, "/v1/catalog?access=api").await;
    assert_eq!(
        ids(&api),
        registry_ids(apps, |app| {
            app.status == Status::Live && app.access.contains(&Access::Api)
        })
    );
}

#[tokio::test]
async fn catalog_rejects_unknown_filter_values() {
    let apps = all_apps().unwrap();
    for (query, code) in [
        ("status=gone", "invalid_status"),
        ("access=carrier_pigeon", "invalid_access"),
        ("client_registration=magic", "invalid_client_registration"),
    ] {
        let (status, body) = get_json(apps, &format!("/v1/catalog?{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"], code);
    }
}

#[tokio::test]
async fn catalog_entry_reports_real_status_registration_and_scopes_for_any_app() {
    let apps = all_apps().unwrap();
    for app in apps {
        let (status, entry) = get_json(apps, &format!("/v1/catalog/{}", app.id)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            entry["status"],
            match app.status {
                Status::Live => "live",
                Status::Pending => "pending",
            }
        );
        assert_eq!(
            entry["client_registration"],
            match app.client_registration {
                ClientRegistration::Cimd => "cimd",
                ClientRegistration::Dcr => "dcr",
                ClientRegistration::OwnApp => "own_app",
                ClientRegistration::ApiKey => "api_key",
                ClientRegistration::CustomerApp => "customer_app",
            }
        );
        assert_eq!(entry["customer_app"], app.customer_app);
        assert_eq!(entry["scopes"], serde_json::json!(app.scopes));
        assert_eq!(entry["probed"], app.probed.to_string());
    }
    let (status, body) = get_json(apps, "/v1/catalog/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "not_found");
}

#[tokio::test]
async fn pending_apps_serve_the_icon_their_entry_advertises() {
    let apps = all_apps().unwrap();
    let pending = apps
        .iter()
        .find(|app| app.status == Status::Pending && app.icon_svg.is_some())
        .unwrap();
    let response = test_router(apps)
        .oneshot(
            Request::builder()
                .uri(format!("/v1/catalog/{}/icon.svg", pending.id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

async fn get_text(apps: &'static [App], uri: &str) -> (StatusCode, String) {
    let response = test_router(apps)
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn catalog_page_lists_every_app_with_status_and_auth() {
    let apps = all_apps().unwrap();
    let (status, page) = get_text(apps, "/catalog").await;
    assert_eq!(status, StatusCode::OK);
    let not_yet = page.find("Not available yet").unwrap();
    for app in apps.iter().filter(|app| app.superseded_by.is_none()) {
        let row = page.find(&format!("<li id=\"{}\">", app.id)).unwrap();
        assert_eq!(row < not_yet, app.status == Status::Live, "{}", app.id);
        assert!(page.contains(html_escape::encode_text(&app.description).as_ref()));
    }
    assert!(page.contains(r#"src="/v1/catalog/notion/icon.svg?v="#));
    assert!(page.contains("MCP + API."));
}

#[tokio::test]
async fn catalog_page_shows_org_setup_with_this_deployments_callback() {
    let apps = all_apps().unwrap();
    let (_, page) = get_text(apps, "/catalog").await;
    let datadog = apps
        .iter()
        .find(|app| app.id.as_str() == "datadog")
        .unwrap();
    let setup = datadog.org_setup.as_ref().unwrap();
    assert!(page.contains("Your organization's admin has to set this up first"));
    assert!(page.contains(html_escape::encode_text(&setup.summary).as_ref()));
    assert!(page.contains(html_escape::encode_text(&setup.steps[0]).as_ref()));
    assert!(page.contains("<code>http://localhost:8080/v1/oauth/callback</code>"));
}

#[tokio::test]
async fn catalog_page_escapes_registry_text() {
    let apps = all_apps().unwrap();
    let mut app = apps[0].clone();
    app.name = "<script>alert(1)</script>".to_owned();
    let (_, page) = get_text(Box::leak(vec![app].into_boxed_slice()), "/catalog").await;
    assert!(!page.contains("<script>"));
    assert!(page.contains("&lt;script&gt;"));
}

#[tokio::test]
async fn every_site_page_links_the_catalog() {
    let apps = all_apps().unwrap();
    for uri in ["/", "/catalog", "/privacy", "/terms", "/slack", "/support"] {
        let (_, page) = get_text(apps, uri).await;
        assert!(page.contains(r#"<a href="/catalog">Catalog</a>"#), "{uri}");
    }
}

/// One Datadog entry is listed; the old US5 one is still served by id, so
/// whoever stored it can still reach it.
#[tokio::test]
async fn catalog_lists_datadog_once_and_keeps_its_old_us5_entry_by_id() {
    for uri in ["/v1/catalog", "/v1/catalog?status=all"] {
        let response = test_router_with_url(all_apps().unwrap(), "https://connect.example")
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let entries: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
        let ids: Vec<&str> = entries
            .iter()
            .filter_map(|entry| entry["id"].as_str())
            .filter(|id| id.starts_with("datadog"))
            .collect();
        assert_eq!(ids, ["datadog"], "{uri}");
    }
    let response = test_router_with_url(all_apps().unwrap(), "https://connect.example")
        .oneshot(
            Request::builder()
                .uri("/v1/catalog/datadog_us5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let (_, page) = get_text(all_apps().unwrap(), "/catalog").await;
    assert!(!page.contains("Datadog (US5)"));
    assert!(page.contains("Datadog"));
}

#[tokio::test]
async fn catalog_carries_org_setup_with_this_deployments_callback() {
    let response = test_router_with_url(all_apps().unwrap(), "https://connect.example")
        .oneshot(
            Request::builder()
                .uri("/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    let datadog = entries
        .iter()
        .find(|entry| entry["id"] == "datadog")
        .unwrap();
    let setup = &datadog["org_setup"];
    assert_eq!(setup["required"], true);
    assert_eq!(
        setup["allowlist_url"],
        "https://connect.example/v1/oauth/callback"
    );
    let jira = entries.iter().find(|entry| entry["id"] == "jira").unwrap();
    assert_eq!(
        jira["org_setup"]["allowlist_url"],
        "https://connect.example/**"
    );
    assert!(
        setup["settings_url"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
    assert!(!setup["steps"].as_array().unwrap().is_empty());
    let notion = entries
        .iter()
        .find(|entry| entry["id"] == "notion")
        .unwrap();
    assert!(notion.get("org_setup").is_none());
}

#[tokio::test]
async fn catalog_labels_managed_oauth_and_omits_api_key_label() {
    let apps = all_apps().unwrap();
    let mut managed = apps
        .iter()
        .find(|app| app.id.as_str() == "github")
        .unwrap()
        .clone();
    managed.status = Status::Live;
    let mut api_key = managed.clone();
    api_key.id = connect_registry::AppId::parse("api-key-example").unwrap();
    api_key.client_registration = ClientRegistration::ApiKey;
    let fixtures = Box::leak(vec![managed, api_key].into_boxed_slice());
    let response = test_router(fixtures)
        .oneshot(
            Request::builder()
                .uri("/v1/catalog")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(entries[0]["oauth_client"], "managed_oauth_app");
    assert!(entries[1].get("oauth_client").is_none());
}

#[tokio::test]
async fn icon_route_returns_embedded_svg_and_404_for_unknown_id() {
    let apps = all_apps().unwrap();
    let response = test_router(apps)
        .oneshot(
            Request::builder()
                .uri("/v1/catalog/notion/icon.svg")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let notion = apps.iter().find(|app| app.id.as_str() == "notion").unwrap();
    assert_eq!(bytes.as_ref(), notion.icon_svg.unwrap().as_bytes());

    let response = test_router(apps)
        .oneshot(
            Request::builder()
                .uri("/v1/catalog/unknown/icon.svg")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn openapi_route_describes_catalog() {
    let response = test_router(all_apps().unwrap())
        .oneshot(
            Request::builder()
                .uri("/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let schema: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(schema["paths"]["/v1/catalog"]["get"].is_object());
    assert!(schema["paths"]["/v1/catalog/{id}"]["get"].is_object());
    assert_eq!(
        schema["components"]["schemas"]["CatalogEntry"]["properties"]["probed"]["format"],
        "date"
    );
    assert!(schema["paths"]["/v1/users/{external_user_id}/connections"]["get"].is_object());
    assert!(
        schema["paths"]["/v1/users/{external_user_id}/connections/{app_id}"]["delete"].is_object()
    );
    assert!(
        schema["paths"]["/v1/users/{external_user_id}/connections/{app_id}/token"]["get"]
            .is_object()
    );
    for method in ["post", "get", "delete"] {
        assert!(schema["paths"]["/v1/users/{external_user_id}/mcp/{app_id}"][method].is_object());
        assert_eq!(
            schema["paths"]["/v1/users/{external_user_id}/mcp/{app_id}"][method]["security"][0]["customer_key"],
            serde_json::json!([])
        );
    }
    let icon_schema = &schema["components"]["schemas"]["CatalogEntry"]["properties"]["icon_url"];
    assert!(
        icon_schema["type"]
            .as_array()
            .is_some_and(|types| types.contains(&serde_json::json!("null"))),
        "{icon_schema}"
    );
    let oauth_schema = &schema["components"]["schemas"]["OAuthClient"];
    assert_eq!(
        oauth_schema["enum"],
        serde_json::json!(["managed_oauth_app", "dcr"])
    );
    assert_eq!(
        schema["components"]["securitySchemes"]["customer_key"]["scheme"],
        "bearer"
    );
    assert_eq!(
        schema["paths"]["/v1/users/{external_user_id}/connections"]["get"]["security"][0]["customer_key"],
        serde_json::json!([])
    );
    for path in ["/v1/connections", "/v1/connections/summary", "/v1/users"] {
        assert_eq!(
            schema["paths"][path]["get"]["security"][0]["customer_key"],
            serde_json::json!([])
        );
    }
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect database tests use runtime-checked SQLx queries"
)]
async fn customer_connection_listing_is_scoped_ordered_filtered_and_safe() {
    use crate::outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository};
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let database = TestDatabase::new().await;
    let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
    let key = repository.create_customer("one").await.unwrap();
    let other_key = repository.create_customer("two").await.unwrap();
    let customer_id = repository.authenticate(&key).await.unwrap();
    let other_id = repository.authenticate(&other_key).await.unwrap();
    let cipher = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([9_u8; 32])).unwrap(),
    )));
    let envelope = domain::Envelope {
        ciphertext: b"private-ciphertext".to_vec(),
        nonce: vec![0; 12],
        encrypted_data_key: b"private-key".to_vec(),
        kms_key_id: "local".into(),
        encryption_version: 1,
        access_token_expires_at: Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        refresh_by: None,
    };
    for (owner, user, app_id, status, time) in [
        (
            customer_id,
            "old-user",
            "notion",
            "active",
            "2026-10-29T09:00:00Z",
        ),
        (
            customer_id,
            "new-user",
            "linear",
            "needs_reauth",
            "2026-10-30T09:00:00Z",
        ),
        (
            customer_id,
            "new-user",
            "notion",
            "active",
            "2026-10-30T09:00:00Z",
        ),
        (
            other_id,
            "other-user",
            "notion",
            "active",
            "2026-10-31T09:00:00Z",
        ),
    ] {
        let id = uuid::Uuid::now_v7();
        repository
            .insert_connection(id, owner, user, app_id, &["read".into()], &envelope)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE connections SET status = $1, created_at = $2::timestamptz WHERE id = $3",
        )
        .bind(status)
        .bind(time)
        .bind(id)
        .execute(database.pool())
        .await
        .unwrap();
    }
    let apps = all_apps().unwrap();
    let app = router(AppState {
        apps,
        service: Arc::new(Service::new(repository.clone())),
        oauth: Arc::new(domain::oauth::OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(outbound::oauth::VendorOAuth::new().unwrap()),
            apps,
            url::Url::parse("http://localhost:8080").unwrap(),
            HashMap::new(),
        )),
        mcp_http: outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: crate::outbound::slack::SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    });
    let get = |path: String, key: &str| {
        Request::builder()
            .uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .body(Body::empty())
            .unwrap()
    };
    let response = app
        .clone()
        .oneshot(get("/v1/connections?limit=2".into(), &key))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let first: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 2);
    assert!(
        first["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["externalUserId"] == "new-user")
    );
    assert_eq!(first["items"][0]["appId"], "notion");
    assert!(first["items"][0]["accessTokenExpiresAt"].is_string());
    let json = first.to_string();
    for secret in [
        "ciphertext",
        "nonce",
        "encrypted",
        "private",
        "\"accessToken\"",
        "refreshToken",
    ] {
        assert!(!json.contains(secret), "leaked {secret}");
    }
    let cursor = first["nextCursor"].as_str().unwrap();
    let mut url = url::Url::parse("http://localhost/v1/connections").unwrap();
    url.query_pairs_mut()
        .append_pair("limit", "2")
        .append_pair("cursor", cursor);
    let second = app
        .clone()
        .oneshot(get(
            format!("{}?{}", url.path(), url.query().unwrap()),
            &key,
        ))
        .await
        .unwrap();
    let second: serde_json::Value =
        serde_json::from_slice(&second.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(second["items"][0]["externalUserId"], "old-user");
    assert!(second["nextCursor"].is_null());
    for (path, expected) in [
        ("/v1/connections?app_id=notion", 2),
        ("/v1/connections?status=needs_reauth", 1),
        ("/v1/connections?app_id=linear&status=active", 0),
    ] {
        let response = app.clone().oneshot(get(path.into(), &key)).await.unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(body["items"].as_array().unwrap().len(), expected);
    }
    for path in [
        "/v1/connections?cursor=bad",
        "/v1/connections?status=bad",
        "/v1/connections?app_id=%3Cbad%3E",
        "/v1/connections?app_id=-bad",
        "/v1/connections?limit=501",
        "/v1/connections?limit=0",
    ] {
        assert_eq!(
            app.clone()
                .oneshot(get(path.into(), &key))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/connections")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    for (key, users, connections, needs_reauth) in [(&key, 2, 3, 1), (&other_key, 1, 1, 0)] {
        let response = app
            .clone()
            .oneshot(get("/v1/connections/summary".into(), key))
            .await
            .unwrap();
        let summary: serde_json::Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(summary["users"], users);
        assert_eq!(summary["connections"], connections);
        assert_eq!(summary["needsReauth"], needs_reauth);
        let response = app
            .clone()
            .oneshot(get("/v1/connections".into(), key))
            .await
            .unwrap();
        let page: serde_json::Value =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert_eq!(page["items"].as_array().unwrap().len(), connections);
    }
    let response = app
        .clone()
        .oneshot(get("/v1/connections/summary".into(), &key))
        .await
        .unwrap();
    let summary: serde_json::Value =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(summary["apps"].as_array().unwrap().len(), 2);
    assert_eq!(
        summary["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|app| app["appId"] == "notion")
            .unwrap()["active"],
        2
    );
    sqlx::query("UPDATE connections SET created_at = '2026-10-20T09:00:00Z' WHERE customer_id = $1 AND external_user_id = 'new-user' AND app_id = 'linear'")
        .bind(customer_id).execute(database.pool()).await.unwrap();
    let first = app
        .clone()
        .oneshot(get("/v1/users?limit=1".into(), &key))
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let first: serde_json::Value =
        serde_json::from_slice(&first.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 1);
    assert_eq!(first["items"][0]["externalUserId"], "old-user");
    let cursor = first["nextCursor"].as_str().unwrap();
    let mut url = url::Url::parse("http://localhost/v1/users").unwrap();
    url.query_pairs_mut()
        .append_pair("limit", "1")
        .append_pair("cursor", cursor);
    let second = app
        .clone()
        .oneshot(get(
            format!("{}?{}", url.path(), url.query().unwrap()),
            &key,
        ))
        .await
        .unwrap();
    let second: serde_json::Value =
        serde_json::from_slice(&second.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(second["items"][0]["externalUserId"], "new-user");
    assert_eq!(
        second["items"][0]["connections"].as_array().unwrap().len(),
        2
    );
    assert_eq!(second["items"][0]["connections"][0]["appId"], "linear");
    assert_eq!(second["items"][0]["connections"][1]["appId"], "notion");
    assert_eq!(
        second["items"][0]["firstConnectedAt"],
        "2026-10-20T09:00:00Z"
    );
    assert!(second["nextCursor"].is_null());
    for secret in [
        "ciphertext",
        "encrypted",
        "private",
        "refreshToken",
        "\"accessToken\"",
    ] {
        assert!(!second.to_string().contains(secret), "leaked {secret}");
    }
    let filtered = app
        .clone()
        .oneshot(get(
            "/v1/users?app_id=linear&status=needs_reauth".into(),
            &key,
        ))
        .await
        .unwrap();
    let filtered: serde_json::Value =
        serde_json::from_slice(&filtered.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(filtered["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        filtered["items"][0]["connections"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for path in [
        "/v1/users?cursor=bad",
        "/v1/users?limit=0",
        "/v1/users?limit=501",
        "/v1/users?status=bad",
        "/v1/users?app_id=-bad",
    ] {
        assert_eq!(
            app.clone()
                .oneshot(get(path.into(), &key))
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
    }
    let other = app
        .clone()
        .oneshot(get("/v1/users".into(), &other_key))
        .await
        .unwrap();
    let other: serde_json::Value =
        serde_json::from_slice(&other.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(other["items"].as_array().unwrap().len(), 1);
    assert_eq!(other["items"][0]["externalUserId"], "other-user");
    sqlx::query("INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes, created_at) VALUES ($1, $2, 'z-user', 'linear', 'active', ARRAY[]::text[], '2026-10-29T09:00:00Z')")
        .bind(uuid::Uuid::now_v7()).bind(customer_id).execute(database.pool()).await.unwrap();
    let tied = app
        .clone()
        .oneshot(get("/v1/users?limit=1".into(), &key))
        .await
        .unwrap();
    let tied: serde_json::Value =
        serde_json::from_slice(&tied.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(tied["items"][0]["externalUserId"], "z-user");
    let mut tie_url = url::Url::parse("http://localhost/v1/users").unwrap();
    tie_url
        .query_pairs_mut()
        .append_pair("limit", "1")
        .append_pair("cursor", tied["nextCursor"].as_str().unwrap());
    let after_tie = app
        .clone()
        .oneshot(get(
            format!("{}?{}", tie_url.path(), tie_url.query().unwrap()),
            &key,
        ))
        .await
        .unwrap();
    let after_tie: serde_json::Value =
        serde_json::from_slice(&after_tie.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(after_tie["items"][0]["externalUserId"], "old-user");
    assert_eq!(
        app.oneshot(
            Request::builder()
                .uri("/v1/users")
                .body(Body::empty())
                .unwrap()
        )
        .await
        .unwrap()
        .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect's test database uses its own runtime migration per connect/docs/decisions.md"
)]
async fn routes_enforce_keys_and_customer_scope() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    use crate::{
        domain::{Grant, GrantCipher},
        outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository},
    };
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let repository = Arc::new(PostgresRepository::new(pool.clone()));
    let key = repository.create_customer("Macro").await.unwrap();
    let other_key = repository.create_customer("Other").await.unwrap();
    let customer_id = repository.authenticate(&key).await.unwrap();
    let cipher = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([8_u8; 32])).unwrap(),
    )));
    let connection_id = uuid::Uuid::now_v7();
    let grant = Grant {
        access_token: "private-access".into(),
        refresh_token: Some("private-refresh".into()),
        token_type: "Bearer".into(),
        expires_at: Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        scopes: vec!["read".into()],
        refresh_by: None,
    };
    let envelope = cipher
        .seal(customer_id, connection_id, &grant)
        .await
        .unwrap();
    repository
        .insert_connection(
            connection_id,
            customer_id,
            "user-a",
            "posthog",
            &grant.scopes,
            &envelope,
        )
        .await
        .unwrap();
    let app = router(AppState {
        apps: all_apps().unwrap(),
        service: Arc::new(Service::new(repository.clone())),
        oauth: Arc::new(domain::oauth::OAuthService::new(
            repository.clone(),
            cipher,
            Arc::new(outbound::oauth::VendorOAuth::new().unwrap()),
            all_apps().unwrap(),
            url::Url::parse("http://localhost:8080").unwrap(),
            HashMap::new(),
        )),
        mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: crate::outbound::slack::SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    });
    let list = "/v1/users/user-a/connections";
    let request = |uri: &str, key: Option<&str>, method: axum::http::Method| {
        let mut builder = Request::builder().uri(uri).method(method);
        if let Some(key) = key {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {key}"));
        }
        builder.body(Body::empty()).unwrap()
    };
    assert_eq!(
        app.clone()
            .oneshot(request(list, None, axum::http::Method::GET))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.clone()
            .oneshot(request(
                list,
                Some("ck_bad_secret"),
                axum::http::Method::GET
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let revoked_id = uuid::Uuid::parse_str(key.split('_').nth(1).unwrap()).unwrap();
    let wrong_secret = format!("ck_{revoked_id}_wrong-secret");
    assert_eq!(
        app.clone()
            .oneshot(request(list, Some(&wrong_secret), axum::http::Method::GET))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    sqlx::query("UPDATE customer_api_keys SET revoked_at = now() WHERE id = $1")
        .bind(revoked_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        app.clone()
            .oneshot(request(list, Some(&key), axum::http::Method::GET))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let response = app
        .clone()
        .oneshot(request(list, Some(&other_key), axum::http::Method::GET))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        0
    );
    // The first customer needs another key after revocation.
    let new_key_id = uuid::Uuid::now_v7();
    let secret = "another-key-secret";
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(secret.as_bytes());
    sqlx::query(
        "INSERT INTO customer_api_keys (id, customer_id, key_hash, prefix) VALUES ($1, $2, $3, $4)",
    )
    .bind(new_key_id)
    .bind(customer_id)
    .bind(&hash[..])
    .bind(&secret[..8])
    .execute(&pool)
    .await
    .unwrap();
    let owner_key = format!("ck_{new_key_id}_{secret}");
    let response = app
        .clone()
        .oneshot(request(list, Some(&owner_key), axum::http::Method::GET))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()[0]["appId"],
        "posthog"
    );
    let token_url = "/v1/users/user-a/connections/posthog/token";
    let response = app
        .clone()
        .oneshot(request(
            token_url,
            Some(&owner_key),
            axum::http::Method::GET,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["accessToken"],
        "private-access"
    );
    assert_eq!(
        app.clone()
            .oneshot(request(
                token_url,
                Some(&other_key),
                axum::http::Method::GET
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    let delete_url = "/v1/users/user-a/connections/posthog";
    assert_eq!(
        app.clone()
            .oneshot(request(
                delete_url,
                Some(&other_key),
                axum::http::Method::DELETE
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    let response = app
        .clone()
        .oneshot(request(
            delete_url,
            Some(&owner_key),
            axum::http::Method::DELETE,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["vendorGrantRevoked"],
        false
    );
    assert_eq!(
        app.clone()
            .oneshot(request(
                token_url,
                Some(&owner_key),
                axum::http::Method::GET
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn expired_token_requires_reauthorization() {
    let database = TestDatabase::new().await;
    let pool = database.pool().clone();
    use crate::{
        domain::{Grant, GrantCipher},
        outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository},
    };
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let repository = Arc::new(PostgresRepository::new(pool));
    let key = repository.create_customer("Macro").await.unwrap();
    let customer_id = repository.authenticate(&key).await.unwrap();
    let cipher = Arc::new(EnvelopeCipher::new(Arc::new(
        LocalKeyWrapper::from_base64(&STANDARD.encode([8_u8; 32])).unwrap(),
    )));
    let id = uuid::Uuid::now_v7();
    let grant = Grant {
        access_token: "expired".into(),
        refresh_token: None,
        token_type: "Bearer".into(),
        expires_at: Some(chrono::Utc::now() - chrono::Duration::hours(1)),
        scopes: vec![],
        refresh_by: None,
    };
    let envelope = cipher.seal(customer_id, id, &grant).await.unwrap();
    repository
        .insert_connection(id, customer_id, "user-a", "posthog", &[], &envelope)
        .await
        .unwrap();
    let app = router(AppState {
        apps: all_apps().unwrap(),
        service: Arc::new(Service::new(repository.clone())),
        oauth: Arc::new(domain::oauth::OAuthService::new(
            repository,
            cipher,
            Arc::new(outbound::oauth::VendorOAuth::new().unwrap()),
            all_apps().unwrap(),
            url::Url::parse("http://localhost:8080").unwrap(),
            HashMap::new(),
        )),
        mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
        google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
        google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
        slack: crate::outbound::slack::SlackApi::new().unwrap(),
        autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
        highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
        admin: None,
        mailer: None,
        signup_daily_limit: None,
    });
    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/users/user-a/connections/posthog/token")
                .header(header::AUTHORIZATION, format!("Bearer {}", key.as_str()))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["error"],
        "needs_reauth"
    );
}

async fn get_page(path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = test_router(all_apps().unwrap())
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn pages_carry_security_headers_and_no_inline_code() {
    for path in [
        "/",
        "/privacy",
        "/terms",
        "/slack",
        "/support",
        "/catalog",
        "/connected",
    ] {
        let (status, headers, body) = get_page(path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(
            headers[header::CONTENT_SECURITY_POLICY],
            security::PAGE_CSP,
            "{path}"
        );
        assert!(
            headers[header::STRICT_TRANSPORT_SECURITY]
                .to_str()
                .unwrap()
                .starts_with("max-age="),
            "{path}"
        );
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff", "{path}");
        assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY", "{path}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        assert!(headers.contains_key("permissions-policy"), "{path}");
        assert_eq!(
            headers["cross-origin-resource-policy"], "same-origin",
            "{path}"
        );
        // The policy runs no inline style or script, so pages carry none.
        assert!(!body.contains("<style"), "{path}");
        assert!(!body.contains("style=\""), "{path}");
        assert!(!body.contains("<script>"), "{path}");
    }
    // A connect flow's window is a customer's popup: no opener policy there.
    let (_, headers, _) = get_page("/connected").await;
    assert!(!headers.contains_key("cross-origin-opener-policy"));
    let (_, headers, _) = get_page("/").await;
    assert_eq!(headers["cross-origin-opener-policy"], "same-origin");
}

#[tokio::test]
async fn pages_load_their_versioned_assets() {
    let (_, _, home) = get_page("/").await;
    for (asset, content_type) in [
        ("/assets/site.css", "text/css"),
        ("/assets/copy.js", "text/javascript"),
    ] {
        let at = home
            .find(&format!("{asset}?v="))
            .unwrap_or_else(|| panic!("{asset}"));
        let url = &home[at..at + home[at..].find('"').unwrap()];
        let (status, headers, body) = get_page(url).await;
        assert_eq!(status, StatusCode::OK, "{url}");
        assert!(
            headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with(content_type),
            "{url}"
        );
        assert!(
            headers[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable"),
            "{url}"
        );
        assert!(!body.is_empty());
    }
}

#[tokio::test]
async fn catalog_icons_are_embeddable_but_inert() {
    let app = all_apps()
        .unwrap()
        .iter()
        .find(|app| app.icon_svg.is_some())
        .unwrap();
    let (status, headers, _) = get_page(&format!("/v1/catalog/{}/icon.svg", app.id.as_str())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cross-origin-resource-policy"], "cross-origin");
    assert_eq!(
        headers[header::CONTENT_SECURITY_POLICY],
        "default-src 'none'; sandbox"
    );
}

#[tokio::test]
async fn forms_posted_from_another_site_are_refused() {
    let post = |site: Option<&'static str>| {
        let mut request = Request::builder()
            .method("POST")
            .uri("/v1/connect/not-a-token")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        test_router(all_apps().unwrap()).oneshot(request.body(Body::from("tenant=x")).unwrap())
    };
    assert_eq!(
        post(Some("cross-site")).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    // Same-origin and non-browser posts reach the handler, which refuses the bad token itself.
    assert_ne!(
        post(Some("same-origin")).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    assert_ne!(post(None).await.unwrap().status(), StatusCode::FORBIDDEN);
}

#[test]
fn log_fields_never_carry_a_callers_raw_app_id() {
    for app in all_apps().unwrap() {
        assert_eq!(domain::log_app_id(app.id.as_str()), app.id.as_str());
    }
    for junk in [
        "todoist\nSet-Cookie: x",
        "",
        "<b>",
        "Todoist",
        &"a".repeat(65),
    ] {
        assert_eq!(domain::log_app_id(junk), "invalid", "{junk:?}");
    }
}

/// Every `href` on a page, in order.
fn hrefs(page: &str) -> Vec<&str> {
    page.split(r#"href=""#)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// Policy links a user can follow on the site or in a connect flow are
/// Connect's own, never Macro's. The two policies may cite Macro's, by name,
/// for what they don't cover: Macro's own products, and the terms Connect's
/// terms build on.
#[tokio::test]
async fn policy_links_are_connects_own() {
    let apps = all_apps().unwrap();
    let cited = [
        ("/privacy", "https://macro.com/privacy/"),
        ("/terms", "https://macro.com/terms"),
    ];
    for uri in [
        "/",
        "/catalog",
        "/privacy",
        "/terms",
        "/slack",
        "/support",
        "/connected",
        "/connected?status=connected&app_id=slack",
        "/connected?status=error&app_id=slack&reason=denied",
    ] {
        let (status, page) = get_text(apps, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        let links = hrefs(&page);
        assert!(links.contains(&"/privacy"), "{uri}");
        assert!(links.contains(&"/terms"), "{uri}");
        for link in links {
            let macros = link.contains("macro.com")
                && ["privacy", "terms", "legal"]
                    .iter()
                    .any(|word| link.contains(word));
            assert!(
                !macros
                    || cited
                        .iter()
                        .any(|&(page, cite)| page == uri && cite == link),
                "{uri} links Macro's policy {link}"
            );
        }
    }
}

/// The page a connect flow ends on names the app as the catalog does
/// ("Slack"), not by its id ("slack"); an id the catalog doesn't know is
/// shown as given.
#[tokio::test]
async fn connected_page_names_the_app_by_its_catalog_name() {
    let apps = all_apps().unwrap();
    let (_, page) = get_text(apps, "/connected?status=connected&app_id=slack").await;
    assert!(page.contains("<h1>Slack is connected</h1>"), "{page}");
    let (_, page) = get_text(apps, "/connected?status=error&app_id=slack&reason=denied").await;
    assert!(page.contains("<h1>Slack didn't connect</h1>"), "{page}");
    let (_, page) = get_text(apps, "/connected?status=connected&app_id=no_such_app").await;
    assert!(page.contains("<h1>no_such_app is connected</h1>"), "{page}");
}

/// Every screen the Slack page shows is served, and the Slack Marketplace
/// listing's landing and support pages exist.
#[tokio::test]
async fn slack_listing_pages_and_screens_are_served() {
    let apps = all_apps().unwrap();
    let (_, page) = get_text(apps, "/slack").await;
    for src in [
        "/slack/consent.png",
        "/slack/connected.png",
        "/slack/home.png",
    ] {
        assert!(page.contains(&format!(r#"src="{src}""#)), "{src}");
        let response = test_router(apps)
            .oneshot(Request::builder().uri(src).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{src}");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "image/png",
            "{src}"
        );
    }
    assert!(page.contains(r#"href="/support""#));
    assert!(!page.contains("Slack's own MCP server"));
}
