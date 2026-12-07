//! The Client ID Metadata Documents, one per public host (and partition).
//!
//! A document's URL is the service's client ID at every authorization server
//! that supports CIMD, so each host's document names that host. Vendors hold
//! them byte for byte: compact JSON, keys sorted, as Macro Connect serves
//! them today. A partitioned document (Macro Connect's client per customer,
//! at `/v1/oauth/clients/{partition}/client-metadata.json`) is the same
//! document named by its own URL, with the shared callback: there is no
//! per-partition callback route.

use bytes::Bytes;
use serde_json::{Value, json};

use super::{
    CALLBACK_PATH, CLIENT_METADATA_PATH, CLIENT_PARTITIONS_PATH, ConnectorService, origin_text,
};
use crate::model::{Error, Result};

/// The client name authorization servers show on consent screens.
const CLIENT_NAME: &str = "Macro Connect";

impl ConnectorService {
    /// The Client ID Metadata Document the edge serves on `host` (the
    /// request's `Host`: the public origin's or an alias's), byte for byte:
    /// `partition` `None` is the shared document at
    /// `/v1/oauth/client-metadata.json`; `Some(p)` the partitioned one at
    /// `/v1/oauth/clients/{p}/client-metadata.json`. `NotFound` for a host
    /// the deployment doesn't serve or a partition not in
    /// `ServiceConfig::cimd_partitions`. No inbound port carries it yet, so
    /// it is an inherent method.
    pub fn client_metadata_document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        let origin = std::iter::once(&self.config.public_origin)
            .chain(self.config.alias_origins.iter().map(|a| &a.origin))
            .find(|o| serves(o, host))
            .ok_or(Error::NotFound)?;
        let origin = origin_text(origin);
        let client_id = match partition {
            None => format!("{origin}{CLIENT_METADATA_PATH}"),
            Some(p) if self.config.cimd_partitions.iter().any(|c| c == p) => {
                format!("{origin}{CLIENT_PARTITIONS_PATH}/{p}/client-metadata.json")
            }
            Some(_) => return Err(Error::NotFound),
        };
        // Keys in sorted order: `serde_json` keeps insertion order here.
        let doc: Value = json!({
            "client_id": client_id,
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
