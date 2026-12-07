//! The Client ID Metadata Document, one per public host.
//!
//! Its URL (`https://{host}/v1/oauth/client-metadata.json`) is the service's
//! client ID at every authorization server that supports CIMD, so each
//! host's document names that host. Vendors hold it byte for byte: compact
//! JSON, keys sorted, as Macro Connect serves it today.

use bytes::Bytes;
use serde_json::{Value, json};

use super::{CALLBACK_PATH, CLIENT_METADATA_PATH, ConnectorService, origin_text};
use crate::model::{Error, Result};

/// The client name authorization servers show on consent screens.
const CLIENT_NAME: &str = "Macro Connect";

impl ConnectorService {
    /// The Client ID Metadata Document the edge serves at
    /// `https://{host}/v1/oauth/client-metadata.json`, byte for byte, for
    /// `host` (the request's `Host`: the public origin's or an alias's). Its
    /// URL is the service's client ID at every authorization server that
    /// supports CIMD, so each host's document names that host. `NotFound` for
    /// a host the deployment doesn't serve. No inbound port carries it yet, so
    /// it is an inherent method.
    pub fn client_metadata_document(&self, host: &str) -> Result<Bytes> {
        let origin = std::iter::once(&self.config.public_origin)
            .chain(self.config.alias_origins.iter().map(|a| &a.origin))
            .find(|o| serves(o, host))
            .ok_or(Error::NotFound)?;
        let origin = origin_text(origin);
        // Keys in sorted order: `serde_json` keeps insertion order here.
        let doc: Value = json!({
            "client_id": format!("{origin}{CLIENT_METADATA_PATH}"),
            "client_name": CLIENT_NAME,
            "grant_types": ["authorization_code", "refresh_token"],
            "redirect_uris": [format!("{origin}{CALLBACK_PATH}")],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        });
        serde_json::to_vec(&doc)
            .map(Bytes::from)
            .map_err(|_| Error::Unavailable)
    }
}

/// Whether `origin` is the host a request named: its host, with its port
/// when it has one.
fn serves(origin: &url::Url, host: &str) -> bool {
    match (origin.host_str(), origin.port()) {
        (Some(h), None) => h.eq_ignore_ascii_case(host),
        (Some(h), Some(p)) => format!("{h}:{p}").eq_ignore_ascii_case(host),
        _ => false,
    }
}

#[cfg(test)]
mod test;
