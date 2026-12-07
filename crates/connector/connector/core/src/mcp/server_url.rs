//! Server URLs the user pastes, and the provider ID each one is.
//!
//! `canonical_server_url` refuses the obvious requests at the service's own
//! network early, with a clear message; `Transport` checks the address again
//! after DNS.

use url::{Host, Url};

use crate::model::{Error, ProviderId, Result};

/// The prefix of every provider ID derived from a server URL.
const ID_PREFIX: &str = "mcp:";
const HTTPS_PREFIX: &str = "https://";
/// Longest pasted URL accepted.
const MAX_URL_LEN: usize = 2048;
/// Host name suffixes that never name a public server.
const PRIVATE_SUFFIXES: [&str; 3] = [".local", ".internal", ".localhost"];

/// Checks a pasted server URL and puts it in one form, so the same server is
/// always the same provider: https, lowercase host, no user name or
/// password, no query or fragment, a public host name (not an IP literal, a
/// single label, `.local`, `.internal` or `.localhost`), no trailing slash.
/// `Invalid` otherwise.
pub fn canonical_server_url(input: &str) -> Result<Url> {
    let bad = |why: &str| Err(Error::Invalid(format!("MCP server URL: {why}")));
    if input.len() > MAX_URL_LEN {
        return bad("too long");
    }
    let Ok(mut url) = Url::parse(input.trim()) else {
        return bad("not a URL");
    };
    if url.scheme() != "https" {
        return bad("must start with https://");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return bad("must not contain a user name or password");
    }
    if url.query().is_some() || url.fragment().is_some() {
        return bad("must not have a query or #fragment");
    }
    match url.host() {
        Some(Host::Domain(domain)) if is_public_name(domain) => {}
        Some(Host::Domain(_)) => return bad("must name a public host"),
        _ => return bad("must use a host name, not an IP address"),
    }

    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(if path.is_empty() { "/" } else { &path });
    Ok(url)
}

/// Whether `url`'s host is a public host name, by the same rules as a
/// pasted server URL: not an IP literal, a single label, `.local`,
/// `.internal` or `.localhost`.
pub(crate) fn has_public_host(url: &Url) -> bool {
    matches!(url.host(), Some(Host::Domain(domain)) if is_public_name(domain))
}

fn is_public_name(domain: &str) -> bool {
    let multi_label = domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.');
    let private = PRIVATE_SUFFIXES.iter().any(|s| domain.ends_with(s));
    multi_label && !private
}

/// A URL as text, without the slash `url` adds to an empty path.
pub(crate) fn text(url: &Url) -> String {
    let s = url.as_str();
    if url.path() == "/" && url.query().is_none() && url.fragment().is_none() {
        s.trim_end_matches('/').to_owned()
    } else {
        s.to_owned()
    }
}

/// The provider a canonical server URL is: `mcp:` and its host and path.
pub fn mcp_provider_id(server_url: &Url) -> ProviderId {
    let text = text(server_url);
    let rest = text.strip_prefix(HTTPS_PREFIX).unwrap_or(&text);
    ProviderId(format!("{ID_PREFIX}{rest}"))
}

/// The canonical server URL an `mcp:` provider ID names; `None` for any
/// other ID. An ID that isn't the canonical form of its own URL is
/// `Invalid`, so one server can't hide behind two IDs.
pub fn server_url_of(id: &ProviderId) -> Option<Result<Url>> {
    let rest = id.0.strip_prefix(ID_PREFIX)?;
    Some(
        canonical_server_url(&format!("{HTTPS_PREFIX}{rest}")).and_then(|url| {
            if mcp_provider_id(&url) == *id {
                Ok(url)
            } else {
                Err(Error::Invalid(format!(
                    "{} is not the canonical ID of its MCP server",
                    id.0
                )))
            }
        }),
    )
}

#[cfg(test)]
mod test;
