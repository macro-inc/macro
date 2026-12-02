#![deny(missing_docs)]
//! Part of `brain_gateway`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! One adapter per provider, each forwarding with Macro's key.

pub mod google;
pub mod openai;

use futures::StreamExt;
use reqwest::header;

use brain_gateway_core::ports::{WireError, WireResponse};

/// The parts of a provider's answer the gateway passes on, and its body as
/// a stream.
pub(crate) fn wire_response(response: reqwest::Response, request_id: &str) -> WireResponse {
    let text = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    WireResponse {
        status: response.status().as_u16(),
        content_type: text(header::CONTENT_TYPE.as_str()),
        request_id: text(request_id),
        retry_after: text(header::RETRY_AFTER.as_str()),
        body: Box::pin(response.bytes_stream().map(|chunk| {
            chunk.map_err(|error| WireError(rootcause::Report::new(error).into_dynamic()))
        })),
    }
}
