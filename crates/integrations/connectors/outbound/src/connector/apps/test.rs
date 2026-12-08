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

/// One OAuth client is one app, named by its provider id; products on that
/// client are its MCP servers.
#[test]
fn a_provider_is_one_app_named_by_its_id() {
    let catalog = [provider("acme", true, &["files", "docs", "sheets"])];
    assert_eq!(app_of("acme"), Some(app("acme")));
    assert_eq!(connect_provider(&app("acme"), &catalog).unwrap().id, "acme");
    assert_eq!(mcp_servers("acme", &catalog), ["files", "docs", "sheets"]);
    assert_eq!(
        surfaces(&app("acme"), &catalog),
        Some(Surfaces::new(true, true))
    );
    assert_eq!(surfaces(&app("acme_files"), &catalog), None);
}

/// Apps on different clients stay apart.
#[test]
fn providers_on_different_clients_are_different_apps() {
    let catalog = [
        provider("notion", true, &[]),
        provider("notion-mcp", false, &["notion"]),
    ];
    assert_eq!(
        surfaces(&app("notion"), &catalog),
        Some(Surfaces::new(false, true))
    );
    assert_eq!(
        surfaces(&app("notion-mcp"), &catalog),
        Some(Surfaces::new(true, false))
    );
}

#[test]
fn a_provider_the_catalog_no_longer_lists_gives_nothing() {
    assert_eq!(surfaces_of("notion-mcp", &[]), Surfaces::new(false, false));
    assert!(mcp_servers("notion-mcp", &[]).is_empty());
}

#[test]
fn an_app_no_provider_is_is_unsupported() {
    assert_eq!(surfaces(&app("slack"), &[]), None);
}
