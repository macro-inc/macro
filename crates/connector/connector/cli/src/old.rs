//! Macro Connect's rows as the migration reads them, and the port it reads
//! them through. Column for column what `services/connect_api/migrations`
//! (macro-inc/macro-connect `30d466b`) defines; nothing here is opened yet.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use macro_kms::KmsCiphertext;
use uuid::Uuid;

/// One `connections` row, with its `grants` envelope and its
/// `connection_tenants` entry joined in.
#[derive(Clone, Debug)]
pub struct OldConnection {
    /// `connections.id`: part of the old seal's binding.
    pub id: Uuid,
    /// `connections.customer_id`: part of the old seal's binding.
    pub customer_id: Uuid,
    /// `connections.external_user_id`: the Macro user ID (`macro|<email>`).
    pub external_user_id: String,
    /// `connections.app_id`: a registry app ID, or `<app>:api`.
    pub app_id: String,
    /// `connections.status`: `active` or `needs_reauth`.
    pub status: String,
    /// `connections.scopes`: what the user granted.
    pub scopes: Vec<String>,
    /// `connections.oauth_issuer`: the authorization server's issuer, or
    /// `connect:api` / `connect:api_key`.
    pub oauth_issuer: Option<String>,
    /// `connections.oauth_client_id`: the client the grant was issued to.
    pub oauth_client_id: Option<String>,
    /// `connections.oauth_registration_kind`: `own_app`, `cimd`, `dcr`,
    /// `customer_app` (NULL for API keys).
    pub oauth_registration_kind: Option<String>,
    /// `connections.vendor_account`: hex SHA-256 of the vendor's user ID.
    pub vendor_account: Option<String>,
    /// `connection_tenants.tenant` (Datadog's site, Zendesk's subdomain).
    pub tenant: Option<String>,
    /// `connection_tenants.mcp_url`, set when the server isn't the app's
    /// templated URL.
    pub tenant_mcp_url: Option<String>,
    /// The `grants` row; `None` when the connection has none.
    pub grant: Option<OldGrant>,
}

/// One `grants` row.
#[derive(Clone, Debug)]
pub struct OldGrant {
    /// The sealed `GrantData` JSON.
    pub envelope: OldEnvelope,
    /// `grants.access_token_expires_at`, a clear copy of the plaintext's.
    pub access_token_expires_at: Option<DateTime<Utc>>,
    /// `grants.refresh_by`: the keep-alive deadline (not in the plaintext).
    pub refresh_by: Option<DateTime<Utc>>,
}

/// Connect's envelope columns (`EnvelopeCipher::seal`, `src/outbound.rs`).
#[derive(Clone, Debug)]
pub struct OldEnvelope {
    /// AES-256-GCM ciphertext followed by its 16-byte tag.
    pub ciphertext: Vec<u8>,
    /// The 12-byte GCM nonce.
    pub nonce: Vec<u8>,
    /// KMS's `CiphertextBlob` of the per-row data key.
    pub encrypted_data_key: KmsCiphertext,
    /// The key ARN KMS returned (`local` for dev's local wrapper).
    pub kms_key_id: String,
    /// Always 1.
    pub encryption_version: i16,
}

/// One `oauth_clients` row: a client Connect registered dynamically.
#[derive(Clone, Debug)]
pub struct OldDcrClient {
    /// The authorization server's issuer.
    pub issuer: String,
    /// The redirect URI registered: part of the secret's seal binding.
    pub redirect_uri: String,
    /// The client ID.
    pub client_id: String,
    /// Whether `replaced_at` is set (a replaced client still backs grants).
    pub replaced: bool,
    /// The sealed secret; `None` for a public client.
    pub secret: Option<OldEnvelope>,
}

/// A read of the old database failed.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    /// The database refused or couldn't be reached.
    #[error("reading Macro Connect's database failed: {0:?}")]
    Internal(rootcause::Report),
}

/// Reads Macro Connect's rows. Production: [`crate::pg_source::PgOldStore`]
/// on a read-only connection to a snapshot copy. `#[async_trait]` because the
/// job holds it as `&dyn OldStore`.
#[async_trait]
pub trait OldStore: Send + Sync {
    /// Every connection of `customer`, oldest first.
    async fn connections(&self, customer: Uuid) -> Result<Vec<OldConnection>, SourceError>;
    /// Every DCR client registration, current and replaced.
    async fn dcr_clients(&self) -> Result<Vec<OldDcrClient>, SourceError>;
}
