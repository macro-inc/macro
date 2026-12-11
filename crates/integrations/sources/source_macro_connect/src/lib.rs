#![deny(missing_docs)]
//! The connector service as a source of connections: Macro is one of its
//! OAuth clients (FAPI 2.0: PAR, PKCE, DPoP, `private_key_jwt`, Grant
//! Management, pushed SETs), through `connector_client`.
//!
//! - Connecting: [`Source::connect`](integrations_core::source::Source)
//!   pushes an authorization request for the app's provider and keeps the
//!   flow (`state`, PKCE verifier) in Redis; the browser consents on the
//!   connector's pages and lands on the web app's callback
//!   (`{app origin}/app/connectors/callback`), which posts `code`, `state`
//!   and `iss` to `/connectors/callback`; [`Source::finish`](integrations_core::source::Source)
//!   checks the flow's user against the caller before redeeming the code.
//! - Catalog: one source app per provider (its id) and one per provider MCP
//!   server (`<provider>/<server>`, a product such as Google Drive). A
//!   product is connected, called and counted through its provider's grant:
//!   the catalog says so with `part_of`, and this source reads a product id
//!   as its provider wherever it is given one.
//! - A connection is one grant: a row in
//!   `connector_connections` whose `grant_id` is the grant id, and its
//!   sealed refresh token and status in `connector_grants`.
//! - MCP and API calls go through the connector's proxy with the grant's
//!   access token and a DPoP proof per request ([`mcp_toolset::signed`]).
//! - The connector pushes grant events (needs reauth, active, revoked) to
//!   [`ConnectorEvents`], mounted by [`routes::vendor_routes`] with the
//!   client keys Macro publishes; [`ConnectorLoginCheck`] runs at startup.

mod access;
mod apps;
pub mod client_jwks;
mod connection;
/// The connector source's connection rows (`connector_connections`).
pub mod connector_connections;
mod events;
mod flows;
mod grants;
pub mod routes;
pub mod signing;
mod source;

pub use access::ConnectorAccess;
pub use client_jwks::{ClientJwk, ClientJwks, ConnectorLoginCheck};
pub use events::{ConnectorEvents, EventRefusal, ReceiveEvents};
pub use flows::RedisFlows;
pub use grants::GrantsRepo;
use integrations_outbound::redirects::VendorRedirects;
#[cfg(any(test, feature = "test-fakes"))]
pub use source::client_failure;
#[cfg(any(test, feature = "test-fakes"))]
pub use source::provider_of_product;
pub use source::{ConnectorSource, ID, INFO};

use connector_client::Signer;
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
