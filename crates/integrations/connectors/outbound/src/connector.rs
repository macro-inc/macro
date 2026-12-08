//! The connector service as a source of connections: Macro is one of its
//! OAuth clients (FAPI 2.0: PAR, PKCE, DPoP, `private_key_jwt`, Grant
//! Management, pushed SETs), through `connector_client`.
//!
//! - Connecting: [`Source::start_connect`](connectors_core::ports::Source)
//!   pushes an authorization request for the app's provider and keeps the
//!   flow (`state`, PKCE verifier) in Redis; the browser consents on the
//!   connector's pages and lands on the web app's callback
//!   (`{app origin}/app/connectors/callback`), which posts `code`, `state`
//!   and `iss` to `/connectors/callback`; the code is redeemed there for the
//!   signed-in user who started the flow (or who manages its account).
//! - A connection is one grant: a row in
//!   `connector_connections` whose `grant_id` is the grant id, and its
//!   sealed refresh token and status in `connector_grants`.
//! - MCP and API calls go through the connector's proxy with the grant's
//!   access token and a DPoP proof per request ([`crate::signed_mcp`]).
//! - The connector pushes grant events (needs reauth, active, revoked) to
//!   [`ConnectorEvents`].

mod access;
mod apps;
mod connection;
mod events;
mod flows;
mod grants;
mod redirects;
pub mod signing;
mod source;

pub(crate) use access::ConnectorAccess;
pub use events::ConnectorEvents;
pub(crate) use flows::RedisFlows;
pub(crate) use grants::GrantsRepo;
pub(crate) use redirects::VendorRedirects;
pub(crate) use source::{ConnectorCatalog, ConnectorSource};

use connector_client::Signer;
use connector_client::jose::JwkSet;
use macro_kms::{AwsKms, DirectCipher, Kms, KmsKeyId};
use std::sync::Arc;
use url::Url;

/// How Macro reaches the connector as its OAuth client.
#[derive(Clone)]
pub struct ConnectorConfig {
    /// The connector's issuer, exactly as its metadata names it (the client
    /// assertion's audience and the redirect's `iss`).
    pub issuer: Url,
    /// The connector's private API origin, where its metadata is read.
    pub api_url: Url,
    /// Macro's client id at the connector.
    pub client_id: String,
    /// What signs Macro's client assertions and DPoP proofs.
    pub signer: Arc<dyn Signer>,
    /// The redirect URI registered for Macro's client.
    pub redirect_uri: Url,
    /// Local stacks only: where the browser reaches the connector's
    /// authorize page when the connector poses as another host (dev's, for
    /// real vendors' callbacks). `None`: the metadata's.
    pub authorize_origin: Option<Url>,
    /// The connector's pinned event signing keys; without them, pushed
    /// events are not accepted.
    pub events_jwks: Option<JwkSet>,
    /// Seals each grant's refresh token (KMS, bound to its user and grant).
    pub grant_cipher: DirectCipher<Arc<dyn Kms>>,
}

impl std::fmt::Debug for ConnectorConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ConnectorConfig")
            .field("issuer", &self.issuer)
            .field("api_url", &self.api_url)
            .field("client_id", &self.client_id)
            .field("kid", &self.signer.kid())
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

/// The cipher that seals grants' refresh tokens under the KMS key `key_id`.
pub async fn grant_cipher(key_id: String) -> Result<DirectCipher<Arc<dyn Kms>>, rootcause::Report> {
    let key =
        KmsKeyId::new(key_id).map_err(|error| rootcause::Report::new(error).into_dynamic())?;
    let config = macro_aws_config::get_macro_aws_config().await;
    Ok(DirectCipher::writer(
        Arc::new(AwsKms::new(&config)) as Arc<dyn Kms>,
        key,
    ))
}

/// The web app's page the connector sends the browser back to.
pub const CALLBACK_PATH: &str = "/app/connectors/callback";

/// `{app_origin}/app/connectors/callback`.
pub fn redirect_uri(app_origin: &Url) -> Result<Url, url::ParseError> {
    app_origin.join(CALLBACK_PATH)
}
