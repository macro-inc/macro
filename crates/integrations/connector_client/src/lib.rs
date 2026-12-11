#![deny(missing_docs)]
//! Macro's client for the connector, an OAuth authorization server and
//! resource server run apart from Macro (FAPI 2.0 with DPoP and
//! `private_key_jwt`, Grant Management, RAR, RFC 7009, SET push).
//!
//! - [`ConnectorClient`]: every endpoint read from the connector's RFC 8414
//!   metadata ([`ConnectorClient::discover`]); PAR, the authorize URL, code
//!   exchange, refresh, client credentials, revoke, Grant Management GET and
//!   DELETE, the providers catalog, and the streaming proxy.
//! - Every token endpoint call carries a fresh `private_key_jwt` client
//!   assertion and a DPoP proof; every resource call a proof with `ath`.
//!   Both are signed by a [`Signer`] (KMS in hosted Macro,
//!   [`LocalSigner`] locally). A `use_dpop_nonce` answer is retried once
//!   with the nonce it gave; the latest nonce per origin is kept.
//! - [`set::SetVerifier`]: the connector's pushed SETs, checked against its
//!   JWKS, fetched from its `/jwks.json` by [`keys::ConnectorKeys`] (never pinned).
//!
//! # The proxy
//!
//! A grant reaches its provider's REST API at
//! `ANY {connector_proxy_endpoint}/<provider>/api/<vendor path>?<query>`
//! ([`ConnectorClient::proxy`]) and its MCP servers at
//! `{connector_proxy_endpoint}/<provider>/mcp/<server>`
//! ([`ConnectorClient::mcp_url`]); `<provider>` must be the grant's. The
//! request's headers and body go as given (its `Authorization` replaced by
//! the grant's DPoP token, no `Base-Url-Override`, which the proxy refuses),
//! the vendor path and query byte for byte; an absolute URI keeps only its
//! path and query. The answer comes back once
//! its head is in; its body then streams, bounded only by
//! [`ClientOptions::idle_timeout`] between reads. Redirects are never
//! followed (a vendor's redirect the connector passes through comes back as
//! the answer; `integrations_outbound` follows it, credentials dropped, for
//! Macro's own calls) and bodies never decompressed: the provider's answer comes
//! back as it sent it, minus hop-by-hop headers. A path the URL type would
//! rewrite (dot segments, raw or percent-encoded, a backslash, characters
//! it percent-encodes) is refused with `Invalid` and nothing is sent: sent
//! as rewritten, it could name another route.
//!
//! # Errors
//!
//! A proxy answer marked `connector-error` is the connector's own error,
//! its JSON body a [`wire::ServiceError`]; a 401 with `invalid_token` is
//! [`Error::InvalidToken`] (refresh and retry). Unmarked proxy answers are
//! the provider's, returned as is. OAuth endpoints' refusals are
//! [`Error::OAuth`] with their code. The connector unreachable, a timeout
//! or a failed signature is `Unavailable`. Logs and spans carry statuses
//! and error kinds, never a body, token, proof, path or query.

use std::time::Duration;

pub mod jose;
pub mod keys;
pub mod proofs;
pub mod set;
pub mod signer;
pub mod wire;

mod client;
mod proxy;

pub use client::{
    AuthorizationRequest, CATALOG_SCOPE, Challenge, ConnectorClient, GRANT_MANAGEMENT_SCOPE, Pkce,
    random_state, resource_challenge,
};
pub use proofs::Actor;
pub use signer::{LocalSigner, SignError, Signer, der_signature_to_raw};
pub use wire::{GrantId, Secret};

/// Seconds a `RateLimited` waits when the answer gave no `Retry-After`.
const DEFAULT_RETRY_AFTER_SECS: u64 = 1;

/// What a call to the connector came to, when it wasn't a success.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// No such grant (or not this client's), or a route that routes
    /// nowhere.
    #[error("not found")]
    NotFound,
    /// The grant needs the user to reconnect.
    #[error("the grant needs reauthorizing")]
    NeedsReauth,
    /// The call needs scopes the grant lacks.
    #[error("the grant lacks scopes")]
    MissingScope {
        /// What it needs.
        needed: Vec<String>,
    },
    /// Paced by the connector.
    #[error("rate limited")]
    RateLimited {
        /// How long to wait.
        retry_after_secs: u64,
    },
    /// Bad input; the message is for humans and never quotes a secret.
    #[error("invalid: {0}")]
    Invalid(String),
    /// The access token is dead (expired, revoked): refresh, then retry.
    #[error("the access token was refused")]
    InvalidToken,
    /// An OAuth endpoint refused the request.
    #[error("the connector refused: {0:?}")]
    OAuth(wire::OAuthErrorCode),
    /// The connector is unreachable or failing, or nothing could be signed;
    /// safe to retry.
    #[error("the connector is unavailable")]
    Unavailable,
}

impl Error {
    /// A fixed name for the error, safe for spans and logs.
    pub fn kind(&self) -> &'static str {
        match self {
            Error::NotFound => "not_found",
            Error::NeedsReauth => "needs_reauth",
            Error::MissingScope { .. } => "missing_scope",
            Error::RateLimited { .. } => "rate_limited",
            Error::Invalid(_) => "invalid",
            Error::InvalidToken => "invalid_token",
            Error::OAuth(_) => "oauth",
            Error::Unavailable => "unavailable",
        }
    }
}

/// What every call answers.
pub type Result<T> = std::result::Result<T, Error>;

/// Timeouts. The defaults suit a caller in the connector's network.
#[derive(Clone, Copy, Debug)]
pub struct ClientOptions {
    /// Opening a connection.
    pub connect_timeout: Duration,
    /// A whole OAuth or JSON call, answer read.
    pub call_timeout: Duration,
    /// The longest wait for the next bytes of a proxied response. A proxied
    /// body has no overall limit.
    pub idle_timeout: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        ClientOptions {
            connect_timeout: Duration::from_secs(5),
            call_timeout: Duration::from_secs(60),
            idle_timeout: Duration::from_secs(300),
        }
    }
}

/// The streaming body of a proxied answer.
pub type Body = http_body_util::combinators::UnsyncBoxBody<bytes::Bytes, BoxError>;

/// A boxed error, for body streams.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
