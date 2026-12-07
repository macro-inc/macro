use super::*;

#[test]
fn names_come_from_the_curated_map_or_the_slug() {
    for (slug, name) in [
        ("github", "GitHub"),
        ("calendly_v2", "Calendly"),
        ("bright_data", "Bright Data"),
        ("klaviyo_oauth", "Klaviyo"),
        ("cloudflare_api_key", "Cloudflare"),
        ("todoist", "Todoist"),
        ("oauth", "Oauth"),
    ] {
        assert_eq!(display_name(slug), name, "{slug}");
    }
}

#[test]
fn the_logo_is_the_servers_site_favicon() {
    assert_eq!(
        favicon("https://mcp.linear.app/mcp").as_deref(),
        Some("https://linear.app/favicon.ico")
    );
    assert_eq!(
        favicon("https://api.ahrefs.com/mcp/mcp").as_deref(),
        Some("https://api.ahrefs.com/favicon.ico")
    );
    assert_eq!(
        favicon("https://mcp.localhost/mcp").as_deref(),
        Some("https://mcp.localhost/favicon.ico")
    );
    assert_eq!(favicon(""), None);
    assert_eq!(favicon("http://mcp.example.com/mcp"), None);
}
