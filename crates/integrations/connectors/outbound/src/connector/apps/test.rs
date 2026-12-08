use super::*;

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider {
        id: id.to_owned(),
        name: id.to_owned(),
        kind,
        icon_url: None,
        scopes: Vec::new(),
        mcp_url: None,
    }
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

#[test]
fn a_provider_serves_the_app_its_id_names() {
    assert_eq!(app_of("notion-mcp"), Some(app("notion")));
    assert_eq!(app_of("google-drive"), Some(app("google_drive")));
    assert_eq!(app_of("google-mail-mcp"), Some(app("gmail")));
}

#[test]
fn a_connect_prefers_the_mcp_provider_named_like_the_app() {
    let catalog = [
        provider("notion", ProviderKind::Api),
        provider("notion-mcp", ProviderKind::Mcp),
    ];
    let chosen = connect_provider(&app("notion"), &catalog).unwrap();
    assert_eq!(chosen.id, "notion-mcp");
    assert_eq!(
        surfaces(&app("notion"), &catalog),
        Some(Surfaces::new(true, false))
    );
}

#[test]
fn a_rest_only_app_connects_its_api() {
    let catalog = [provider("jira", ProviderKind::Api)];
    assert_eq!(
        surfaces(&app("jira"), &catalog),
        Some(Surfaces::new(false, true))
    );
}

#[test]
fn a_rest_grant_listed_with_an_mcp_url_also_serves_mcp() {
    let catalog = [Provider {
        mcp_url: Some(url::Url::parse("https://mcp.linear.app/mcp").unwrap()),
        ..provider("linear", ProviderKind::Api)
    }];
    assert_eq!(
        surfaces(&app("linear"), &catalog),
        Some(Surfaces::new(true, true))
    );
    assert_eq!(
        api_mcp_server("linear", &catalog).unwrap().as_str(),
        "https://mcp.linear.app/mcp"
    );
    assert!(api_mcp_server("jira", &catalog).is_none());
}

#[test]
fn granola_connects_through_its_api() {
    let catalog = [
        provider("granola", ProviderKind::Api),
        provider("granola-mcp", ProviderKind::Mcp),
    ];
    assert_eq!(
        connect_provider(&app("granola"), &catalog).unwrap().id,
        "granola"
    );
}

#[test]
fn an_app_no_provider_serves_is_unsupported() {
    assert_eq!(surfaces(&app("slack"), &[]), None);
}

/// Apps Macro imports from keep a connection that gives their API: through
/// the connector's REST provider when available, otherwise its MCP provider.
#[test]
fn an_import_app_prefers_rest_but_can_connect_over_mcp() {
    let catalog = [
        provider("hubspot-mcp", ProviderKind::Mcp),
        provider("attio-mcp", ProviderKind::Mcp),
        provider("clickup-mcp", ProviderKind::Mcp),
        provider("jira-mcp", ProviderKind::Mcp),
        provider("jira", ProviderKind::Api),
    ];
    for app_slug in ["hubspot", "attio", "clickup"] {
        assert_eq!(
            surfaces(&app(app_slug), &catalog),
            Some(Surfaces::new(true, false)),
            "{app_slug}"
        );
        assert_eq!(
            connect_provider(&app(app_slug), &catalog).unwrap().id,
            format!("{app_slug}-mcp")
        );
    }
    assert_eq!(connect_provider(&app("jira"), &catalog).unwrap().id, "jira");
    assert_eq!(
        surfaces(&app("jira"), &catalog),
        Some(Surfaces::new(false, true))
    );
}

#[test]
fn vendor_apps_connect_using_the_existing_canonical_slugs() {
    let mappings = [
        ("linear", "linear"),
        ("notion", "notion-mcp"),
        ("airtable_oauth", "airtable-mcp"),
        ("apify", "apify-mcp"),
        ("apollo_io_oauth", "apollo-mcp"),
        ("calendly_v2", "calendly-mcp"),
        ("cloudflare_api_key", "cloudflare-mcp"),
        ("coda", "coda-mcp"),
        ("datadog", "datadog-mcp"),
        ("dropbox", "dropbox-mcp"),
        ("grafana", "grafana-mcp"),
        ("klaviyo", "klaviyo-mcp"),
        ("monday", "monday-mcp"),
        ("netlify", "netlify-mcp"),
        ("openphone", "quo-mcp"),
        ("paypal", "paypal-mcp"),
        ("posthog", "posthog-mcp"),
        ("sentry", "sentry-mcp"),
        ("stripe", "stripe-mcp"),
        ("todoist", "todoist-mcp"),
        ("trello", "trello-mcp"),
        ("typeform", "typeform-mcp"),
        ("vercel_token_auth", "vercel-mcp"),
        ("webflow", "webflow-mcp"),
    ];
    let catalog: Vec<_> = mappings
        .iter()
        .map(|(_, id)| {
            if *id == "linear" {
                Provider {
                    mcp_url: Some(url::Url::parse("https://mcp.linear.app/mcp").unwrap()),
                    ..provider(id, ProviderKind::Api)
                }
            } else {
                provider(id, ProviderKind::Mcp)
            }
        })
        .collect();
    for (slug, id) in mappings {
        let chosen = connect_provider(&app(slug), &catalog).unwrap();
        assert_eq!(chosen.id, id, "{slug}");
        assert_eq!(
            surfaces(&app(slug), &catalog),
            Some(Surfaces::new(true, slug == "linear"))
        );
    }
    assert!(connect_provider(&app("mux"), &catalog).is_none());
}

/// Macro's own OAuth apps never go to the connector, whatever it lists.
#[test]
fn the_connector_never_serves_macros_own_apps() {
    let catalog = [
        provider("github-mcp", ProviderKind::Mcp),
        provider("google-mail-mcp", ProviderKind::Mcp),
        provider("google-calendar-mcp", ProviderKind::Mcp),
        provider("slack", ProviderKind::Api),
    ];
    for app_slug in ["github", "gmail", "google_calendar", "slack"] {
        assert!(
            connect_provider(&app(app_slug), &catalog).is_none(),
            "{app_slug}"
        );
        assert_eq!(surfaces(&app(app_slug), &catalog), None, "{app_slug}");
    }
}
