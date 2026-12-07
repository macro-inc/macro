//! Executing a request that has already been decided.
//!
//! The dumbest adapter in the crate, deliberately. By the time a request
//! arrives here it is addressed at its upstream and stamped with the right
//! credential, so there is nothing left to decide and nothing here should look
//! like a decision.

use http_body_util::{BodyDataStream, BodyExt};
use {connectors_outbound::guarded_http, connectors_outbound::guarded_http::AddressPolicy};

use agent_egress_core::error::EgressError;
use agent_egress_core::model::{
    BoxError, ProxyRequest, ProxyResponse, TrustedService, TrustedServiceCall,
};
use agent_egress_core::ports::Forwarder;

/// Forwards over a shared reqwest client.
pub struct ReqwestForwarder {
    policy: AddressPolicy,
    client: reqwest::Client,
    /// Macro's own connector service and the client pinned to its host.
    trusted: Option<(TrustedService, reqwest::Client)>,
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

        Ok(Self {
            policy,
            client,
            trusted: None,
        })
    }

    /// Forward requests the egress service marked [`TrustedServiceCall`] to
    /// Macro's own connector service at `service`, on its private address:
    /// through a client that resolves only its host, follows no redirect,
    /// and sends only URLs on exactly its origin. Every other request keeps
    /// the guarded client.
    pub fn with_trusted_service(mut self, service: TrustedService) -> Result<Self, EgressError> {
        let client = guarded_http::pinned_client_builder(service.host())
            .build()
            .map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "could not build the connector service's http client: {error}"
                ))
            })?;
        self.trusted = Some((service, client));
        Ok(self)
    }

    /// The client for `request`: the pinned one for a marked call on the
    /// trusted service's origin, the guarded one for anything unmarked.
    fn client_for(
        &self,
        trusted_call: bool,
        request: &reqwest::Request,
    ) -> Result<&reqwest::Client, EgressError> {
        if !trusted_call {
            guarded_http::check_url(self.policy, request.url())
                .map_err(|error| EgressError::Upstream(rootcause::report!(error).into()))?;
            return Ok(&self.client);
        }
        match &self.trusted {
            Some((service, client)) if service.admits(request.url()) => Ok(client),
            _ => Err(EgressError::InsecureUpstream(request.url().clone())),
        }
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
        let trusted_call = request.extensions().get::<TrustedServiceCall>().is_some();
        let mut request = request;
        if trusted_call {
            // Macro's own service joins this trace; its proxy keeps the
            // context from the vendor. Third parties get none of ours.
            macro_tower_layers::inject_trace_headers(request.headers_mut());
        }
        let request = request.map(|body| reqwest::Body::wrap_stream(BodyDataStream::new(body)));
        let request = reqwest::Request::try_from(request).map_err(|error| {
            EgressError::Internal(rootcause::report!("request is not sendable: {error}"))
        })?;

        let client = self.client_for(trusted_call, &request)?;
        let response = client.execute(request).await.map_err(|error| {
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

/// Why a send failed, as fixed words: reqwest's own `Display` stops at
/// "error sending request" and leaves out why (refused, reset, timed out),
/// which is the part anyone debugging needs. The causes' own text is left
/// out: it can quote what the peer sent (a TLS certificate's names, an HTTP/2
/// GOAWAY's debug data). Callers drop the URL first: a custom server's
/// URL is whatever its owner typed, query credentials included, and the span
/// already names its host.
fn with_causes(error: &reqwest::Error) -> String {
    let stage = if error.is_timeout() {
        "timed out"
    } else if error.is_connect() {
        "could not connect"
    } else {
        "failed"
    };
    let io = std::iter::successors(std::error::Error::source(error), |cause| cause.source())
        .find_map(|cause| cause.downcast_ref::<std::io::Error>());
    match io {
        Some(io) => format!("{error}: {stage}: {}", io.kind()),
        None => format!("{error}: {stage}"),
    }
}

#[cfg(test)]
mod test;
