use super::*;

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider {
        id: ProviderId(id.to_owned()),
        name: id.to_owned(),
        kind,
        icon_url: None,
        scopes: Vec::new(),
    }
}

fn app_named(id: &str) -> Option<String> {
    app_of(&ProviderId(id.to_owned())).map(|app| app.as_str().to_owned())
}

/// Providers serve the app their id names, or the slug Macro has always
/// used for it.
#[test]
fn providers_map_to_macro_slugs() {
    let cases = [
        ("notion-mcp", "notion"),
        ("notion", "notion"),
        ("google-drive", "google_drive"),
        ("google-mail-mcp", "gmail"),
        ("google-sheet-mcp", "google_sheets"),
        ("quo-mcp", "openphone"),
        ("datadog-mcp", "datadog"),
        ("datadog-eu-mcp", "datadog"),
        ("slack", "slack"),
        ("youtube", "youtube_data_api"),
        ("wispr-flow-mcp", "wispr_flow"),
    ];
    for (provider, app) in cases {
        assert_eq!(app_named(provider).as_deref(), Some(app), "{provider}");
    }
    assert_eq!(app_named("Not A Slug"), None);
}

/// Every mapping names a valid slug.
#[test]
fn every_mapped_slug_parses() {
    for (_, app) in PROVIDER_APPS.iter().chain(CONNECT_PROVIDERS) {
        assert!(ConnectorId::parse(app).is_ok(), "{app}");
    }
}

/// The connect flow starts at the MCP provider named like the app, the
/// configured provider, or the only one there is.
#[test]
fn connect_provider_prefers_the_apps_mcp_server() {
    let catalog = vec![
        provider("datadog-eu-mcp", ProviderKind::Mcp),
        provider("datadog-ap1-mcp", ProviderKind::Mcp),
        provider("datadog-mcp", ProviderKind::Mcp),
        provider("notion", ProviderKind::Api),
        provider("notion-mcp", ProviderKind::Mcp),
        provider("granola", ProviderKind::Api),
        provider("granola-mcp", ProviderKind::Mcp),
        provider("linear", ProviderKind::Api),
        provider("google-sheet-mcp", ProviderKind::Mcp),
    ];
    let chosen = |slug: &str| {
        connect_provider(&ConnectorId::parse(slug).unwrap(), &catalog, None)
            .map(|provider| provider.0)
    };
    assert_eq!(chosen("datadog").as_deref(), Some("datadog-mcp"));
    assert_eq!(chosen("notion").as_deref(), Some("notion-mcp"));
    assert_eq!(chosen("granola").as_deref(), Some("granola"));
    assert_eq!(chosen("linear").as_deref(), Some("linear"));
    assert_eq!(chosen("google_sheets").as_deref(), Some("google-sheet-mcp"));
    assert_eq!(chosen("asana"), None);
}

/// A connect for one surface starts at the app's provider of that kind
/// (an import asks for the REST API), and falls back to the default when
/// the app has none.
#[test]
fn connect_provider_for_a_surface_picks_that_kind() {
    let catalog = vec![
        provider("notion", ProviderKind::Api),
        provider("notion-mcp", ProviderKind::Mcp),
        provider("jira", ProviderKind::Api),
        provider("jira-mcp", ProviderKind::Mcp),
        provider("granola", ProviderKind::Api),
        provider("granola-mcp", ProviderKind::Mcp),
        provider("asana-mcp", ProviderKind::Mcp),
        provider("linear", ProviderKind::Api),
    ];
    let chosen = |slug: &str, surface| {
        connect_provider(&ConnectorId::parse(slug).unwrap(), &catalog, Some(surface))
            .map(|provider| provider.0)
    };
    assert_eq!(
        chosen("notion", ConnectSurface::Api).as_deref(),
        Some("notion")
    );
    assert_eq!(chosen("jira", ConnectSurface::Api).as_deref(), Some("jira"));
    assert_eq!(
        chosen("notion", ConnectSurface::Mcp).as_deref(),
        Some("notion-mcp")
    );
    // Asked for MCP, Granola's configured REST default gives way.
    assert_eq!(
        chosen("granola", ConnectSurface::Mcp).as_deref(),
        Some("granola-mcp")
    );
    // No provider of the asked kind: the default.
    assert_eq!(
        chosen("asana", ConnectSurface::Api).as_deref(),
        Some("asana-mcp")
    );
    assert_eq!(
        chosen("linear", ConnectSurface::Mcp).as_deref(),
        Some("linear")
    );
    assert_eq!(chosen("trello", ConnectSurface::Api), None);
}

/// A provider the catalog no longer lists is read from its id.
#[test]
fn unlisted_provider_kind_comes_from_its_id() {
    let catalog = vec![provider("linear", ProviderKind::Api)];
    assert!(!is_mcp(&ProviderId("linear".to_owned()), &catalog));
    assert!(is_mcp(&ProviderId("gone-mcp".to_owned()), &catalog));
    assert!(!is_mcp(&ProviderId("gone".to_owned()), &catalog));
}

/// Linear's REST token also serves its MCP server: the app has both
/// surfaces from its one REST provider, and only Linear does.
#[test]
fn a_rest_provider_serving_mcp_gives_its_app_mcp() {
    let catalog = vec![
        provider("linear", ProviderKind::Api),
        provider("notion", ProviderKind::Api),
    ];
    let linear = ConnectorId::parse("linear").unwrap();
    let notion = ConnectorId::parse("notion").unwrap();

    assert_eq!(surfaces(&linear, &catalog), Some(Surfaces::new(true, true)));
    assert_eq!(
        surfaces(&notion, &catalog),
        Some(Surfaces::new(false, true))
    );
    assert_eq!(
        api_mcp_server(&ProviderId("linear".to_owned())).map(String::from),
        Some("https://mcp.linear.app/mcp".to_owned())
    );
    assert_eq!(api_mcp_server(&ProviderId("notion".to_owned())), None);
}

/// Google Drive's REST token also serves Google's Drive MCP server, as in
/// Connect: the app has MCP and its API from its one REST provider, so the
/// importer keeps reading the same connection.
#[test]
fn google_drive_rest_provider_serves_googles_drive_mcp() {
    let catalog = vec![provider("google-drive", ProviderKind::Api)];
    let drive = ConnectorId::parse("google_drive").unwrap();

    assert_eq!(surfaces(&drive, &catalog), Some(Surfaces::new(true, true)));
    assert_eq!(
        api_mcp_server(&ProviderId("google-drive".to_owned())).map(String::from),
        Some("https://drivemcp.googleapis.com/mcp/v1".to_owned())
    );
}
