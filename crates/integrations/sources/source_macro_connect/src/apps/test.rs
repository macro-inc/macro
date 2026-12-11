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

/// One OAuth client is one app, named by its provider id; products on that
/// client are its MCP servers.
#[test]
fn a_provider_is_one_app_named_by_its_id() {
    let catalog = [provider("acme", true, &["files", "docs", "sheets"])];
    assert_eq!(connect_provider("acme", &catalog).unwrap().id, "acme");
    assert_eq!(mcp_servers("acme", &catalog), ["files", "docs", "sheets"]);
    assert_eq!(surfaces_of("acme", &catalog), Surfaces::new(true, true));
    assert!(connect_provider("acme_files", &catalog).is_none());
}

/// Apps on different clients stay apart.
#[test]
fn providers_on_different_clients_are_different_apps() {
    let catalog = [
        provider("notion", true, &[]),
        provider("notion-mcp", false, &["notion"]),
    ];
    assert_eq!(surfaces_of("notion", &catalog), Surfaces::new(false, true));
    assert_eq!(
        surfaces_of("notion-mcp", &catalog),
        Surfaces::new(true, false)
    );
}

#[test]
fn a_provider_the_catalog_no_longer_lists_gives_nothing() {
    assert_eq!(surfaces_of("notion-mcp", &[]), Surfaces::new(false, false));
    assert!(mcp_servers("notion-mcp", &[]).is_empty());
}

#[test]
fn an_app_no_provider_is_is_unsupported() {
    assert!(connect_provider("slack", &[]).is_none());
}
