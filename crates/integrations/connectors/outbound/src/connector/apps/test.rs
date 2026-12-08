use super::*;

/// A provider with the REST API when `api`, and the MCP servers `mcp`.
fn provider(id: &str, api: bool, mcp: &[&str]) -> Provider {
    Provider {
        id: id.to_owned(),
        name: id.to_owned(),
        icon_url: None,
        scopes: Vec::new(),
        api,
        mcp: mcp.iter().map(|server| (*server).to_owned()).collect(),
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
        provider("notion", true, &[]),
        provider("notion-mcp", false, &["notion"]),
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
    let catalog = [provider("jira", true, &[])];
    assert_eq!(
        surfaces(&app("jira"), &catalog),
        Some(Surfaces::new(false, true))
    );
}

#[test]
fn a_grant_reaching_both_its_api_and_an_mcp_server_serves_both() {
    let catalog = [provider("google-drive", true, &["drive"])];
    assert_eq!(
        surfaces(&app("google_drive"), &catalog),
        Some(Surfaces::new(true, true))
    );
    assert_eq!(
        mcp_server("google-drive", &catalog).as_deref(),
        Some("drive")
    );
    assert!(mcp_server("jira", &catalog).is_none());
}

#[test]
fn a_provider_the_catalog_no_longer_lists_gives_nothing() {
    assert_eq!(surfaces_of("notion-mcp", &[]), Surfaces::new(false, false));
}

#[test]
fn granola_connects_through_its_api() {
    let catalog = [
        provider("granola", true, &[]),
        provider("granola-mcp", false, &["granola"]),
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
/// a provider with the REST API when available, otherwise over MCP.
#[test]
fn an_import_app_prefers_rest_but_can_connect_over_mcp() {
    let catalog = [
        provider("hubspot-mcp", false, &["hubspot"]),
        provider("attio-mcp", false, &["attio"]),
        provider("clickup-mcp", false, &["clickup"]),
        provider("jira-mcp", false, &["jira"]),
        provider("jira", true, &[]),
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
