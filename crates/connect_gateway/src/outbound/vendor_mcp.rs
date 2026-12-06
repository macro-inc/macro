//! The gateway's client for vendors' MCP servers.

use std::time::{Duration, Instant};

use reqwest::{Method, header::HeaderMap};

use crate::domain::{ForwardBody, VendorMcpPort, VendorUnreachable};

/// What the gateway forwards of a client's request: its method and the
/// headers its deny list let through.
pub struct ForwardedRequest {
    /// The client's HTTP method.
    pub method: Method,
    /// The client's headers, filtered.
    pub headers: HeaderMap,
}

/// A vendor's answer, and when its request went out: the inbound adapter
/// streams it back and times its first byte from `sent_at`.
pub struct VendorAnswer {
    /// The vendor's response, its body unread.
    pub response: reqwest::Response,
    /// When the request that got it was sent.
    pub sent_at: Instant,
}

/// A client for vendors' MCP servers: no redirects, no compression, a
/// five-minute read timeout for event streams.
#[derive(Clone)]
pub struct VendorMcp {
    http: reqwest::Client,
}

impl VendorMcp {
    /// Builds the one client.
    pub fn new() -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(300))
            .user_agent(connect_core::outbound::USER_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            // Vendors answer the gateway uncompressed (see `mcp/headers.rs`):
            // in this workspace another crate turns on reqwest's `gzip`.
            .no_gzip()
            .build()?;
        Ok(Self { http })
    }

    /// One request to a vendor's MCP server, carrying this span's trace
    /// context. The span never records the error's text: a `reqwest::Error`
    /// quotes the URL, which for a tenant app names the customer's host.
    #[tracing::instrument(
        name = "connect.mcp.vendor_http",
        skip_all,
        fields(attempt = attempt, vendor_status = tracing::field::Empty, error_kind = tracing::field::Empty)
    )]
    pub async fn send(
        &self,
        method: Method,
        url: &str,
        mut headers: HeaderMap,
        access_token: &str,
        body: reqwest::Body,
        attempt: u8,
    ) -> Result<reqwest::Response, reqwest::Error> {
        macro_tower_layers::inject_trace_headers(&mut headers);
        let sent = self
            .http
            .request(method, url)
            .headers(headers)
            .bearer_auth(access_token)
            .body(body)
            .send()
            .await;
        let span = tracing::Span::current();
        match &sent {
            Ok(response) => span.record("vendor_status", response.status().as_u16()),
            Err(error) => span.record("error_kind", error_kind(error)),
        };
        sent
    }
}

/// A transport failure as one fixed word, for spans and logs: never the
/// error's text, which quotes the URL.
pub fn error_kind(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_body() || error.is_decode() {
        "body"
    } else {
        "request"
    }
}

impl VendorMcpPort for VendorMcp {
    type Forwarded = ForwardedRequest;
    type Stream = reqwest::Body;
    type Answer = VendorAnswer;

    async fn send(
        &self,
        forwarded: &ForwardedRequest,
        url: &str,
        access_token: &str,
        body: ForwardBody<reqwest::Body>,
        attempt: u8,
    ) -> Result<VendorAnswer, VendorUnreachable> {
        let body = match body {
            ForwardBody::Replayable(bytes) => reqwest::Body::from(bytes),
            ForwardBody::Streaming(stream) => stream,
        };
        let sent_at = Instant::now();
        let response = VendorMcp::send(
            self,
            forwarded.method.clone(),
            url,
            forwarded.headers.clone(),
            access_token,
            body,
            attempt,
        )
        .await
        .map_err(|_| VendorUnreachable)?;
        Ok(VendorAnswer { response, sent_at })
    }

    fn status(answer: &VendorAnswer) -> u16 {
        answer.response.status().as_u16()
    }
}

#[cfg(test)]
mod test;
