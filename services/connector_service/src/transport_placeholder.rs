//! PLACEHOLDER(cprod-transport): stands in for `connector_outbound`'s reqwest
//! `Transport` until branch cprod-transport merges into connector-prod. Every
//! call is refused as `Unavailable`, so nothing reaches the internet without
//! the real adapter's private-address and redirect guards. Delete this file
//! and wire the real adapter in `app.rs` once it lands; never ship it.

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::model::{Body, Error, Result};
use connector_core::ports::outbound::Transport;

/// Refuses every request.
pub struct RefusingTransport;

// `#[async_trait]`: the port is object-safe (`Arc<dyn Transport>`).
#[async_trait]
impl Transport for RefusingTransport {
    async fn send(&self, _req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        tracing::error!(
            kind = "transport_placeholder",
            "outbound call refused: no transport wired"
        );
        Err(Error::Unavailable)
    }

    async fn stream(&self, _req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        tracing::error!(
            kind = "transport_placeholder",
            "outbound call refused: no transport wired"
        );
        Err(Error::Unavailable)
    }
}
