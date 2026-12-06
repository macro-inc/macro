//! Every page Connect renders, written to files for a person to look at.

use connect_site::render::*;

/// Writes the site's pages to `target/site` under the repository, to look at
/// a design change without a running stack: `cargo test -p connect_server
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
        (
            "signup.html",
            connect_accounts::test_support::signup_page::form(None, "", base),
        ),
        (
            "signup-error.html",
            connect_accounts::test_support::signup_page::form(
                Some("signup_limit"),
                "you@example.com",
                base,
            ),
        ),
        (
            "created.html",
            connect_accounts::test_support::signup_page::created(&signed, base),
        ),
        (
            "privacy.html",
            prose(
                "Privacy policy",
                include_str!("../../connect_site/pages/privacy.html"),
                true,
            ),
        ),
        (
            "slack.html",
            prose(
                "Slack",
                include_str!("../../connect_site/pages/slack.html"),
                true,
            ),
        ),
        (
            "support.html",
            prose(
                "Support",
                include_str!("../../connect_site/pages/support.html"),
                true,
            ),
        ),
        (
            "connected.html",
            connected(Some("connected"), Some("notion"), None),
        ),
        (
            "failed.html",
            connected(Some("error"), Some("notion"), Some("access_denied")),
        ),
        (
            "expired.html",
            connect_connections::test_support::expired_connect_page_html(),
        ),
        (
            "connect-failed.html",
            connect_connections::test_support::connect_failed_page(),
        ),
        (
            "installed.html",
            connect_connections::test_support::installed_page_html(),
        ),
        (
            "onward.html",
            onward("https://slack.com/oauth/v2/authorize"),
        ),
        (
            "terms.html",
            prose(
                "Terms of service",
                include_str!("../../connect_site/pages/terms.html"),
                true,
            ),
        ),
        (
            "org-setup.html",
            connect_connections::test_support::org_setup_page(&org_setup()),
        ),
        (
            "api-key.html",
            connect_connections::test_support::api_key_page(
                &connect_connections::domain::oauth::ApiKeySetup {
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
            connect_connections::test_support::tenant_page(
                &connect_connections::domain::oauth::TenantSetup {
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
            connect_connections::test_support::tenant_page(
                &connect_connections::domain::oauth::TenantSetup {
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
            connect_connections::test_support::tenant_client_page(
                &connect_connections::domain::oauth::TenantClientSetup {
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
            connect_connections::test_support::customer_app_page(
                &connect_connections::domain::oauth::CustomerAppSetup {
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
fn org_setup() -> connect_connections::domain::oauth::RequiredOrgSetup {
    connect_connections::domain::oauth::RequiredOrgSetup {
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
