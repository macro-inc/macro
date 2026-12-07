use super::*;

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider {
        id: id.to_owned(),
        name: id.to_owned(),
        kind,
        icon_url: None,
        scopes: Vec::new(),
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
    let catalog = [provider("linear", ProviderKind::Api)];
    assert_eq!(
        surfaces(&app("linear"), &catalog),
        Some(Surfaces::new(false, true))
    );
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
