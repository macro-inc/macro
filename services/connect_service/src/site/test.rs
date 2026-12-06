use super::*;

#[test]
fn gated_keeps_only_the_matching_blocks() {
    let template = "a<!--open-->O<!--/open-->b<!--closed-->C<!--/closed-->c";
    assert_eq!(gated(template, true), "aObc");
    assert_eq!(gated(template, false), "abCc");
}

#[test]
fn homepage_offers_signup_only_where_it_is_open() {
    let open = home(true, "https://connect.example", 12);
    assert!(open.contains(r#"href="/signup""#));
    assert!(open.contains("curl -d email=you@example.com https://connect.example/v1/signup"));
    assert!(open.contains("12 tools are live"));
    let closed = home(false, "https://connect.example", 12);
    assert!(!closed.contains("/signup"));
    assert!(!closed.contains("<!--"));
}

#[test]
fn llms_txt_documents_the_signup_call_only_where_it_is_open() {
    let open = llms(true, "https://connect.example");
    assert!(open.contains("curl -d email=you@example.com https://connect.example/v1/signup"));
    assert!(!open.contains("{{BASE}}"));
    let closed = llms(false, "https://connect.example");
    assert!(!closed.contains("/v1/signup"));
    assert!(closed.contains("Signup is closed"));
    assert!(closed.contains("https://connect.example/v1/connect-sessions"));
}

#[test]
fn connected_page_escapes_what_the_query_carries() {
    let page = connected(Some("error"), Some("<b>"), Some("<script>"));
    assert!(!page.contains("<script>"));
    assert!(!page.contains("<b>"));
    assert!(connected(Some("connected"), Some("notion"), None).contains("notion is connected"));
}

/// Writes the site's pages to `target/site` under the repository, to look at
/// a design change without a running stack: `cargo test -p connect_service
/// dump_pages -- --ignored`, then open or serve that directory.
#[test]
#[ignore = "writes files; run by hand"]
fn dump_pages() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/site");
    std::fs::create_dir_all(&dir).unwrap();
    let base = "https://connect.dev.macro.com";
    let signed: connect_client::wire::SignedUp = serde_json::from_value(serde_json::json!({
        "account": {"id": "01a1d07c-2f5e-7c41-9a0e-3b1f4c8d2e10", "name": "you@example.com",
            "status": "active", "redirect_origins": [], "billing_email": "you@example.com",
            "created_at": "2026-11-12T16:00:00Z", "self_serve": true},
        "key": {"id": "01a1d07c-3000-7000-8000-000000000000", "name": null, "prefix": "ck_3fQ9",
            "created_at": "2026-11-12T16:00:00Z", "last_used_at": null, "revoked_at": null,
            "current": false},
        "secret": "ck_3fQ9xW7Lr2mVtB8nKj5HdYc1ZsEa6GuP0oNiTqMvRy4"
    }))
    .unwrap();
    let pages = [
        ("index.html", home(true, base, 42)),
        ("closed.html", home(false, base, 42)),
        ("signup.html", crate::signup::page::form(None, "", base)),
        (
            "signup-error.html",
            crate::signup::page::form(Some("signup_limit"), "you@example.com", base),
        ),
        ("created.html", crate::signup::page::created(&signed, base)),
        (
            "privacy.html",
            prose(
                "Privacy policy",
                include_str!("../../pages/privacy.html"),
                true,
            ),
        ),
        (
            "slack.html",
            prose("Slack", include_str!("../../pages/slack.html"), true),
        ),
        (
            "support.html",
            prose("Support", include_str!("../../pages/support.html"), true),
        ),
        (
            "connected.html",
            connected(Some("connected"), Some("notion"), None),
        ),
        (
            "failed.html",
            connected(Some("error"), Some("notion"), Some("access_denied")),
        ),
        ("expired.html", crate::expired_connect_page_html()),
        ("connect-failed.html", crate::connect_failed_page()),
        ("installed.html", crate::installed_page_html()),
        (
            "onward.html",
            onward("https://slack.com/oauth/v2/authorize"),
        ),
        (
            "terms.html",
            prose(
                "Terms of service",
                include_str!("../../pages/terms.html"),
                true,
            ),
        ),
        ("org-setup.html", crate::org_setup_page(&org_setup())),
        (
            "api-key.html",
            crate::api_key_page(
                &crate::domain::oauth::ApiKeySetup {
                    app_name: "Recruit CRM".into(),
                    label: "API token".into(),
                    help: "Find it under Admin settings, then API & integrations.".into(),
                    settings_url: "https://app.recruitcrm.io/settings".into(),
                    prefix: None,
                },
                Some("Recruit CRM refused that key. Check it and try again."),
            ),
        ),
        (
            "tenant.html",
            crate::tenant_page(
                &crate::domain::oauth::TenantSetup {
                    app_name: "Atlassian".into(),
                    label: "Your site".into(),
                    help: "The address you open Jira at, like yourteam.atlassian.net.".into(),
                    stored: None,
                    byo: true,
                    choices: vec![],
                    chosen: None,
                },
                None,
            ),
        ),
        (
            "tenant-choice.html",
            crate::tenant_page(
                &crate::domain::oauth::TenantSetup {
                    app_name: "Datadog".into(),
                    label: "Datadog site".into(),
                    help: "The site your Datadog organization is on.".into(),
                    stored: Some("us5.datadoghq.com".into()),
                    byo: false,
                    choices: vec![
                        ("datadoghq.com".into(), "US1 (app.datadoghq.com)".into()),
                        ("us5.datadoghq.com".into(), "US5 (us5.datadoghq.com)".into()),
                    ],
                    chosen: None,
                },
                None,
            ),
        ),
        (
            "tenant-client.html",
            crate::tenant_client_page(
                &crate::domain::oauth::TenantClientSetup {
                    app_name: "Salesforce".into(),
                    mcp_url: "https://yourorg.my.salesforce.com/mcp".into(),
                    setup: org_setup().setup,
                    allowlist_url: Some(format!("{base}/v1/oauth/callback")),
                    stored_client_id: None,
                },
                None,
            ),
        ),
        (
            "customer-app.html",
            crate::customer_app_page(
                &crate::domain::oauth::CustomerAppSetup {
                    manifest_url: format!("{base}/v1/slack/manifest.json"),
                    stored_client_id: None,
                },
                None,
            ),
        ),
    ];
    for (name, html) in pages {
        std::fs::write(dir.join(name), html).unwrap();
    }
}

/// An app its org's admin sets up first, for `dump_pages`.
fn org_setup() -> crate::domain::oauth::RequiredOrgSetup {
    crate::domain::oauth::RequiredOrgSetup {
        app_name: "Salesforce".into(),
        setup: connect_registry::OrgSetup {
            summary: "A Salesforce admin allows Macro Connect once; until then connecting fails."
                .into(),
            steps: vec![
                "Open Setup, then External Client App Manager.".into(),
                "Add Macro Connect and allow all users.".into(),
            ],
            settings_url: "https://help.salesforce.com".into(),
            required: true,
            allowlist: None,
        },
        allowlist_url: Some("https://connect.dev.macro.com/v1/oauth/callback".into()),
    }
}

#[test]
fn onward_page_navigates_to_the_escaped_url_without_script() {
    let page = onward("https://vendor.example/authorize?a=1&b=\"x\"");
    assert!(!page.contains("<script"));
    assert!(page.contains(r#"<meta http-equiv="refresh" content="0;url=https://vendor.example/authorize?a=1&amp;b=&quot;x&quot;">"#));
    assert!(page.contains(r#"href="https://vendor.example/authorize?a=1&amp;b=&quot;x&quot;""#));
    assert_eq!(
        crate::test_support::onward_url(&page).as_deref(),
        Some("https://vendor.example/authorize?a=1&b=\"x\"")
    );
}

#[test]
fn connect_flow_pages_link_connects_own_policies() {
    for page in [
        bare("Connect Slack", "<h1>Connect Slack</h1>"),
        onward("https://slack.com/oauth/v2/authorize"),
        connected(Some("connected"), Some("slack"), None),
    ] {
        assert!(page.contains(r#"<a href="/privacy">Privacy</a>"#));
        assert!(page.contains(r#"<a href="/terms">Terms</a>"#));
        assert!(!page.contains("macro.com/privacy"));
        assert!(!page.contains("macro.com/terms"));
    }
}

/// What `/privacy` says Connect asks Google for: each Google bullet's
/// `data-app` and the scopes in its `data-scopes`, the scopes its sentence
/// was written against.
fn disclosed_google_apps(policy: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut disclosed = std::collections::BTreeMap::new();
    for item in policy.split(r#"<li data-app=""#).skip(1) {
        let (app, rest) = item.split_once('"').unwrap();
        let scopes = rest
            .split_once(r#"data-scopes=""#)
            .and_then(|(_, rest)| rest.split_once('"'))
            .unwrap_or_else(|| panic!("/privacy: the bullet for {app} has no data-scopes"))
            .0;
        let mut scopes: Vec<String> = scopes.split_whitespace().map(str::to_owned).collect();
        scopes.sort();
        assert!(
            disclosed.insert(app.to_owned(), scopes).is_none(),
            "/privacy: {app} has two bullets"
        );
    }
    disclosed
}

/// Every Google scope a live app asks for, MCP and API consent together.
fn requested_google_apps(
    apps: &[connect_registry::App],
) -> std::collections::BTreeMap<String, Vec<String>> {
    apps.iter()
        .filter(|app| app.status == connect_registry::Status::Live)
        .filter_map(|app| {
            let mut scopes: Vec<String> = app
                .scopes
                .iter()
                .chain(app.api.iter().flat_map(|api| &api.scopes))
                .filter(|scope| scope.starts_with("https://www.googleapis.com/auth/"))
                .cloned()
                .collect();
            scopes.sort();
            scopes.dedup();
            (!scopes.is_empty()).then(|| (app.id.as_str().to_owned(), scopes))
        })
        .collect()
}

/// The differences between the policy's Google list and the catalog, one
/// line each; empty when the policy discloses exactly what is requested.
fn google_disclosure_gaps(policy: &str, apps: &[connect_registry::App]) -> Vec<String> {
    let disclosed = disclosed_google_apps(policy);
    let requested = requested_google_apps(apps);
    let mut gaps = Vec::new();
    for (app, scopes) in &requested {
        match disclosed.get(app) {
            None => gaps.push(format!(
                "{app} is live and asks Google for {scopes:?}, and /privacy doesn't disclose it"
            )),
            Some(said) if said != scopes => gaps.push(format!(
                "{app} asks Google for {scopes:?}, and /privacy was written for {said:?}"
            )),
            Some(_) => {}
        }
    }
    for app in disclosed.keys().filter(|app| !requested.contains_key(*app)) {
        gaps.push(format!(
            "/privacy discloses {app}, which isn't a live Google app in the catalog"
        ));
    }
    gaps
}

/// The privacy policy's Google list is the catalog's: Google's verification
/// compares the two. A Google app going live, leaving, or changing its scopes
/// fails here until `pages/privacy.html` says, in a sentence a person reads,
/// what the new access reaches, and its `data-scopes` names the scopes that
/// sentence covers. Bump the policy's effective date with it.
#[test]
fn privacy_policy_discloses_every_google_app_in_the_catalog() {
    let gaps = google_disclosure_gaps(
        include_str!("../../pages/privacy.html"),
        connect_registry::all_apps().unwrap(),
    );
    assert!(gaps.is_empty(), "{}", gaps.join("\n"));
}

#[test]
fn a_google_app_the_policy_doesnt_cover_is_caught() {
    let policy = include_str!("../../pages/privacy.html");
    let apps = connect_registry::all_apps().unwrap();
    let mut added = apps.to_vec();
    let mut keep = added
        .iter()
        .find(|app| app.id.as_str() == "google_tasks")
        .unwrap()
        .clone();
    keep.id = connect_registry::AppId::parse("google_keep").unwrap();
    keep.scopes = vec!["https://www.googleapis.com/auth/keep".to_owned()];
    keep.api = None;
    added.push(keep);
    assert_eq!(
        google_disclosure_gaps(policy, &added),
        [
            r#"google_keep is live and asks Google for ["https://www.googleapis.com/auth/keep"], and /privacy doesn't disclose it"#
        ]
    );

    let mut rescoped = apps.to_vec();
    let analytics = rescoped
        .iter_mut()
        .find(|app| app.id.as_str() == "google_analytics")
        .unwrap();
    analytics.scopes = vec!["https://www.googleapis.com/auth/analytics.edit".to_owned()];
    assert_eq!(google_disclosure_gaps(policy, &rescoped).len(), 1);

    let removed: Vec<_> = apps
        .iter()
        .filter(|app| app.id.as_str() != "youtube")
        .cloned()
        .collect();
    assert_eq!(
        google_disclosure_gaps(policy, &removed),
        ["/privacy discloses youtube, which isn't a live Google app in the catalog"]
    );
}

#[test]
fn every_font_the_stylesheet_names_is_served() {
    let named: Vec<&str> = CSS
        .split("url(")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(url, _)| url))
        .collect();
    assert!(!named.is_empty(), "the stylesheet names no fonts");
    for url in named {
        assert!(
            FONTS
                .iter()
                .any(|(path, bytes)| *path == url && bytes.starts_with(b"wOF2")),
            "{url} isn't served as a woff2 font"
        );
    }
}
