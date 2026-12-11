//! The icon of a server added by URL. Its own, from its MCP `serverInfo`
//! (recorded on its row when Macro first dials it), else its site's favicon
//! at the conventional address the unfurl service also falls back to, else
//! a monogram of its name. Consumers load the URL through the image proxy
//! and show the monogram when the favicon does not load.

use integrations_core::models::ServerUrl;
use integrations_core::serving::Icon;
use integrations_outbound::icons;
use integrations_outbound::mcp_servers::models::McpServerRecord;
use url::Url;

#[cfg(test)]
mod test;

/// The icon of the server at `url` stored as `record`.
pub(crate) fn server_icon(url: &ServerUrl, record: &McpServerRecord) -> Icon {
    record
        .icon_url
        .as_deref()
        .and_then(|icon| Icon::parse(icon).ok())
        .or_else(|| site_favicon(url.as_str()))
        .unwrap_or_else(|| icons::monogram(&record.server_name))
}

/// The favicon of the site serving `server`: its registrable domain's, so
/// `mcp.example.com` shows `example.com`'s. `None` for a server that is not
/// `https:` or has no registrable domain (an IP address, `localhost`).
fn site_favicon(server: &str) -> Option<Icon> {
    let parsed = Url::parse(server).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = psl::domain_str(parsed.domain()?)?;
    let favicon = unfurl_core::favicon::favico_url(&format!("https://{host}")).ok()?;
    Icon::parse(&favicon).ok()
}
