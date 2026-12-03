//! Executing a request that has already been decided.
//!
//! The dumbest adapter in the crate, deliberately. By the time a request
//! arrives here it is addressed at its upstream and stamped with the right
//! credential, so there is nothing left to decide and nothing here should look
//! like a decision.

use connectors::guarded_http::{self, AddressPolicy};
use http_body_util::{BodyDataStream, BodyExt};

use crate::domain::error::EgressError;
use crate::domain::model::{BoxError, ProxyRequest, ProxyResponse};
use crate::domain::ports::Forwarder;

/// Forwards over a shared reqwest client.
pub struct ReqwestForwarder {
    policy: AddressPolicy,
    client: reqwest::Client,
}

impl ReqwestForwarder {
    /// Build the forwarder.
    ///
    /// Three settings are load-bearing:
    ///
    /// - [`guarded_http::client_builder`]: outside local development only
    ///   public addresses are reached, judged on the address connected to,
    ///   since a custom server's URL is whatever its owner typed.
    /// - no redirects. reqwest follows up to ten redirects by
    ///   default, which would replay a request - stamped credential and all -
    ///   at whatever host the response named. A redirect is the upstream's
    ///   answer and belongs to the caller, who can decide about it.
    /// - no timeout. `Client::timeout` bounds the *whole* request including the
    ///   response body, and both bodies here are long-lived by design: an MCP
    ///   event stream stays open for a tool call, a packfile takes as long as
    ///   the repository is big.
    pub fn new(policy: AddressPolicy) -> Result<Self, EgressError> {
        let client = guarded_http::client_builder(policy)
            .build()
            .map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "could not build the egress http client: {error}"
                ))
            })?;

        Ok(Self { policy, client })
    }
}

impl Forwarder for ReqwestForwarder {
    #[tracing::instrument(skip_all, err, fields(
        method = %request.method(),
        host = request.uri().host(),
        status = tracing::field::Empty,
    ))]
    async fn forward(&self, request: ProxyRequest) -> Result<ProxyResponse, EgressError> {
        // Streamed both ways. `wrap_stream` rather than `Body::wrap` because
        // the latter wants a `Sync` body and a request body arriving off a
        // socket is not one; the cost is trailers, which neither MCP nor git
        // sends.
        let request = request.map(|body| reqwest::Body::wrap_stream(BodyDataStream::new(body)));
        let request = reqwest::Request::try_from(request).map_err(|error| {
            EgressError::Internal(rootcause::report!("request is not sendable: {error}"))
        })?;

        guarded_http::check_url(self.policy, request.url())
            .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
        let response = self.client.execute(request).await.map_err(|error| {
            EgressError::Upstream(rootcause::report!(
                "upstream did not answer: {}",
                with_causes(&error.without_url())
            ))
        })?;
        tracing::Span::current().record("status", response.status().as_u16());

        // Statuses pass through untouched, including failures: MCP and git both
        // use them semantically, and swallowing a 401 into an error of our own
        // is how a caller ends up with an unexplained hang.
        let response: http::Response<reqwest::Body> = response.into();

        Ok(response.map(|body| {
            body.map_err(|error| Box::new(error) as BoxError)
                .boxed_unsync()
        }))
    }
}

/// `error` and every cause under it. reqwest's own `Display` stops at "error
/// sending request" and leaves out why (refused, reset, TLS, DNS), which is the
/// part anyone debugging a failed upstream needs. Callers drop the URL first:
/// a custom server's URL is whatever its owner typed, query credentials
/// included, and the span already names its host. An I/O cause is named by
/// its kind alone.
fn with_causes(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(next) = cause {
        text.push_str(": ");
        // An I/O error's text can quote what the upstream presented (a TLS
        // certificate's names and addresses): name only its kind.
        if let Some(io) = next.downcast_ref::<std::io::Error>() {
            text.push_str(&io.kind().to_string());
            break;
        }
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
}

#[cfg(test)]
mod test;
