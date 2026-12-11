//! What a broker page request says about the browser it came from.
//!
//! MCP clients open the sign-in in very different places: a tab, a popup, a
//! native app's webview, or a browser the client runs itself. When a sign-in
//! stops, these fields are the only record of where it was running.

#[cfg(test)]
mod test;

use axum::http::{HeaderMap, HeaderName, header};

/// Longest user agent kept, so a padded header cannot flood the log.
const MAX_USER_AGENT_LEN: usize = 256;

/// Fetch metadata header naming what the request is for.
const SEC_FETCH_DEST: HeaderName = HeaderName::from_static("sec-fetch-dest");
/// Fetch metadata header naming how the request's initiator relates to this
/// origin; browsers set it on every request.
pub(crate) const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// The browser behind one broker request, for logs.
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct BrowserContext {
    /// The `User-Agent`, cut to `MAX_USER_AGENT_LEN` characters.
    pub user_agent: Option<String>,
    /// `Sec-Fetch-Dest`: `document` for a tab or popup, `iframe` when framed.
    pub fetch_dest: Option<String>,
    /// `Sec-Fetch-Site`: how the page that sent the browser here relates to it.
    pub fetch_site: Option<String>,
    /// Whether the request carried the browser binding cookie.
    pub has_binding_cookie: bool,
}

impl BrowserContext {
    /// Reads the request's headers; `has_binding_cookie` comes from the jar.
    pub(crate) fn from_headers(headers: &HeaderMap, has_binding_cookie: bool) -> Self {
        let text = |name: &HeaderName| {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::trim)
                .filter(|value| !value.is_empty())
        };

        Self {
            user_agent: text(&header::USER_AGENT)
                .map(|agent| agent.chars().take(MAX_USER_AGENT_LEN).collect()),
            fetch_dest: text(&SEC_FETCH_DEST).map(str::to_owned),
            fetch_site: text(&SEC_FETCH_SITE).map(str::to_owned),
            has_binding_cookie,
        }
    }
}
