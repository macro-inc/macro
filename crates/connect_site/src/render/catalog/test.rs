use super::*;
use connect_registry::{Status, all_apps};

fn entry(id: &str, name: &str, description: &str, status: CatalogStatus) -> CatalogEntry {
    CatalogEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        access: vec!["mcp".to_owned()],
        connector: Connector::VendorMcp,
        status,
        client_registration: ClientRegistration::Dcr,
        customer_app: false,
        oauth_client: None,
        scopes: Vec::new(),
        api_scopes: Vec::new(),
        api_auth: None,
        probed: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        mcp_url: String::new(),
        icon_url: None,
        pipedream_app_slugs: Vec::new(),
        org_setup: None,
    }
}

#[test]
fn every_registry_app_has_one_row_in_its_status_section() {
    let apps = all_apps().unwrap();
    let entries: Vec<_> = apps
        .iter()
        .map(|app| {
            entry(
                app.id.as_str(),
                &app.name,
                &app.description,
                match app.status {
                    Status::Live => CatalogStatus::Live,
                    Status::Pending => CatalogStatus::Pending,
                },
            )
        })
        .collect();
    let html = render(&entries, false);
    let available = html.find("<h2>Available (").unwrap();
    let pending = html.find("<h2>Not available yet (").unwrap();
    let live_count = entries
        .iter()
        .filter(|entry| entry.status == CatalogStatus::Live)
        .count();
    assert!(live_count > 0);
    assert!(live_count < entries.len());
    assert!(available < pending);
    assert!(html.contains(&format!("<h2>Available ({live_count})</h2>")));
    assert!(html.contains(&format!(
        "<h2>Not available yet ({})</h2>",
        entries.len() - live_count
    )));
    assert_eq!(html.matches("<li id=").count(), entries.len());
    for entry in &entries {
        let marker = format!(r#"<li id="{}">"#, entry.id);
        assert_eq!(html.matches(&marker).count(), 1, "{}", entry.id);
        let position = html.find(&marker).unwrap();
        if entry.status == CatalogStatus::Live {
            assert!(position > available && position < pending, "{}", entry.id);
        } else {
            assert!(position > pending, "{}", entry.id);
        }
    }
}

#[test]
fn names_and_descriptions_are_html_escaped() {
    let html = render(
        &[entry(
            "escaped",
            "<b>x</b>",
            "A & B <script>bad</script>",
            CatalogStatus::Live,
        )],
        false,
    );
    assert!(html.contains("<h3>&lt;b&gt;x&lt;/b&gt;</h3>"));
    assert!(html.contains("<p>A &amp; B &lt;script&gt;bad&lt;/script&gt;</p>"));
    assert!(!html.contains("<b>x</b>"));
    assert!(!html.contains("<script>"));
}

#[test]
fn page_loads_only_its_catalog_icon() {
    let mut app = entry("alpha", "Alpha", "Read records", CatalogStatus::Live);
    app.icon_url = Some("/v1/catalog/alpha/icon.svg?v=123".to_owned());
    let html = render(&[app], false);
    assert_eq!(html.matches("src=").count(), 1);
    assert!(html.contains(r#"src="/v1/catalog/alpha/icon.svg?v=123""#));
    for forbidden in [
        "<script",
        "<iframe",
        "@import",
        "url(",
        "http://",
        "https://",
        "analytics",
        "pixel",
    ] {
        assert!(!html.contains(forbidden), "{forbidden}");
    }
    // The one link is the site's own stylesheet.
    assert_eq!(html.matches("<link").count(), 1);
    assert!(html.contains(r#"<link rel="stylesheet" href="/assets/site.css?v="#));
}

#[test]
fn an_api_that_takes_the_users_key_is_labelled_mcp_and_api_key() {
    let mut mcp = entry("mcp", "Mcp", "MCP only", CatalogStatus::Live);
    mcp.api_auth = None;
    let mut oauth = entry("oauth", "OAuth", "MCP and API", CatalogStatus::Live);
    oauth.access.push("api".to_owned());
    oauth.api_auth = Some(ApiAuth::Oauth);
    let mut key = entry("key", "Key", "MCP and keyed API", CatalogStatus::Live);
    key.access.push("api".to_owned());
    key.api_auth = Some(ApiAuth::ApiKey);
    key.client_registration = ClientRegistration::Cimd;
    assert_eq!(access_label(&mcp), "MCP");
    assert_eq!(access_label(&oauth), "MCP + API");
    assert_eq!(access_label(&key), "MCP + API key");
    // The MCP consent is still OAuth; the key is only the API's.
    assert_eq!(
        auth_label(&key),
        "OAuth, with a client ID metadata document"
    );
    let html = render(&[key], false);
    assert!(html.contains("MCP + API key"), "{html}");
}

#[test]
fn catalog_page_is_pinned() {
    let mut live = entry(
        "alpha",
        "Alpha & Co",
        "Reads <records>",
        CatalogStatus::Live,
    );
    live.icon_url = Some("/v1/catalog/alpha/icon.svg?v=123&x=\"y\"".to_owned());
    live.access.push("api".to_owned());
    let pending = entry("beta", "beta", "Not yet", CatalogStatus::Pending);
    let mut org = entry("gamma", "Gamma", "Needs an admin", CatalogStatus::Live);
    org.client_registration = ClientRegistration::OwnApp;
    org.org_setup = Some(OrgSetup {
        summary: "An admin allows Macro Connect once & then it works.".to_owned(),
        steps: vec!["Open <Setup>.".to_owned(), "Allow all users.".to_owned()],
        settings_url: "https://vendor.example/settings?a=1&b=\"2\"".to_owned(),
        required: true,
        allowlist_url: Some("https://connect.example/v1/oauth/callback".to_owned()),
    });
    crate::render::test::assert_page("catalog", &render(&[live, pending, org], true));
}
