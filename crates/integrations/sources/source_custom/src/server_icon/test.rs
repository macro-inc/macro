use super::*;
use integrations_outbound::mcp_servers::models::MacroUserIdStr;
use macro_user_id::cowlike::CowLike;

fn record(name: &str, icon_url: Option<&str>) -> McpServerRecord {
    McpServerRecord {
        user_id: MacroUserIdStr::parse_from_str("macro|user@example.com")
            .unwrap()
            .into_owned(),
        url: String::new(),
        server_name: name.to_owned(),
        credentials: None,
        static_auth: None,
        enabled: true,
        icon_url: icon_url.map(str::to_owned),
    }
}

fn url(address: &str) -> ServerUrl {
    ServerUrl::parse(address).unwrap()
}

#[test]
fn the_servers_own_icon_comes_first() {
    let icon = server_icon(
        &url("https://mcp.example.com/mcp"),
        &record("Example", Some("https://example.com/logo.png")),
    );
    assert_eq!(icon.as_str(), "https://example.com/logo.png");
}

#[test]
fn an_unshowable_stored_icon_falls_back_to_the_sites_favicon() {
    let icon = server_icon(
        &url("https://mcp.example.com/mcp"),
        &record("Example", Some("http://example.com/logo.png")),
    );
    assert_eq!(icon.as_str(), "https://example.com/favicon.ico");
}

#[test]
fn the_favicon_is_the_registrable_domains() {
    let icon = server_icon(
        &url("https://tools.mcp.example.co.uk/mcp"),
        &record("Tools", None),
    );
    assert_eq!(icon.as_str(), "https://example.co.uk/favicon.ico");
    let icon = server_icon(&url("https://example.com/mcp"), &record("Example", None));
    assert_eq!(icon.as_str(), "https://example.com/favicon.ico");
}

#[test]
fn a_server_with_no_site_gets_a_monogram() {
    let icon = server_icon(&url("http://localhost:3000/mcp"), &record("Local", None));
    assert_eq!(icon, icons::monogram("Local"));
    assert!(icon.as_str().starts_with("data:image/svg+xml"));
}
