//! The connector's wire types, as its API sends and takes them (the wire
//! contract: RFC 8414 metadata, RFC 9126 PAR, RFC 6749 tokens, RAR
//! `authorization_details`, Grant Management -03, the providers catalog and
//! the proxy's errors). Written here, not shared with the service's code.

use std::fmt;

use serde::{Deserialize, Serialize};
use url::Url;
use zeroize::Zeroize;

/// The proxy's own errors carry this header, its value the error's kind.
pub const ERROR_HEADER: &str = "connector-error";

/// The old base-URL override header. The proxy refuses it (`400 invalid`),
/// so it is never sent.
pub const BASE_URL_OVERRIDE: &str = "base-url-override";

/// A secret value (a token, a code, a verifier). `Debug` never prints it and
/// it is wiped from memory when dropped.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Wraps `value`.
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }

    /// The value, to send. Never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret(<redacted>)")
    }
}

/// A grant's id at the connector: opaque, never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GrantId(String);

impl GrantId {
    /// `id`, if it is one: non-empty, visible ASCII only (it goes in URL
    /// paths and spans).
    pub fn parse(id: impl Into<String>) -> Result<Self, InvalidGrantId> {
        let id = id.into();
        let printable = id.bytes().all(|byte| byte.is_ascii_graphic());
        if id.is_empty() || !printable || id.contains('/') {
            return Err(InvalidGrantId);
        }
        Ok(GrantId(id))
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for GrantId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for GrantId {
    type Error = InvalidGrantId;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        GrantId::parse(id)
    }
}

impl From<GrantId> for String {
    fn from(id: GrantId) -> Self {
        id.0
    }
}

/// Not a grant id.
#[derive(Debug, thiserror::Error)]
#[error("not a grant id")]
pub struct InvalidGrantId;

/// The connector's authorization server metadata (RFC 8414), with its
/// extensions. Clients read every endpoint from here.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Metadata {
    /// The issuer: the connector's public origin, as a string compared
    /// exactly (no trailing slash added).
    pub issuer: String,
    /// Where the browser goes, with `client_id` and `request_uri` only.
    pub authorization_endpoint: Url,
    /// RFC 9126 PAR.
    pub pushed_authorization_request_endpoint: Url,
    /// RFC 6749 token endpoint.
    pub token_endpoint: Url,
    /// RFC 7009 revocation.
    pub revocation_endpoint: Url,
    /// Grant Management: `{grant_management_endpoint}/{grant_id}`.
    pub grant_management_endpoint: Url,
    /// The connector's SET signing keys. Macro pins them in its config
    /// instead of reading this.
    pub jwks_uri: Url,
    /// The proxy: `{connector_proxy_endpoint}/{path}`.
    pub connector_proxy_endpoint: Url,
    /// The providers catalog.
    pub connector_providers_endpoint: Url,
    /// The DPoP algorithms the connector takes.
    #[serde(default)]
    pub dpop_signing_alg_values_supported: Vec<String>,
    /// Whether the redirect carries `iss` (RFC 9207).
    #[serde(default)]
    pub authorization_response_iss_parameter_supported: bool,
}

/// A grant management action (Grant Management -03 §5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantAction {
    /// A new grant.
    Create,
    /// Add to an existing grant (step-up on a missing scope).
    Merge,
    /// Swap the grant's credential in place (a reconnect of the same
    /// vendor account).
    Replace,
}

impl GrantAction {
    /// The form value.
    pub fn as_str(self) -> &'static str {
        match self {
            GrantAction::Create => "create",
            GrantAction::Merge => "merge",
            GrantAction::Replace => "replace",
        }
    }
}

/// What a connection is to: a provider from the catalog, or an MCP server
/// pasted by URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConnectionTarget {
    /// A catalog provider (`connector_defs` id).
    Provider {
        /// The provider id.
        provider: String,
    },
    /// An MCP server by URL.
    Server {
        /// Its URL.
        server_url: Url,
    },
}

/// The vendor account a grant is for, from the connector's identify step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VendorAccount {
    /// The vendor's id for the account.
    pub id: String,
    /// A label to show (an email, a workspace name).
    pub label: String,
}

/// One `authorization_details` entry of type `connection` (RAR). Asked for
/// in PAR; granted (with `account` and the scopes actually granted) in the
/// token response and grant reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "connection")]
pub struct ConnectionDetail {
    /// The provider or server.
    #[serde(flatten)]
    pub target: ConnectionTarget,
    /// Scopes asked for, or granted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    /// Provider-specific inputs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Map<String, serde_json::Value>>,
    /// The vendor account, on a granted entry only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<VendorAccount>,
}

impl ConnectionDetail {
    /// A request for `provider` with its default scopes.
    pub fn provider(provider: impl Into<String>) -> Self {
        ConnectionDetail {
            target: ConnectionTarget::Provider {
                provider: provider.into(),
            },
            scopes: Vec::new(),
            params: None,
            account: None,
        }
    }

    /// The provider id, for a catalog provider's entry.
    pub fn provider_id(&self) -> Option<&str> {
        match &self.target {
            ConnectionTarget::Provider { provider } => Some(provider),
            ConnectionTarget::Server { .. } => None,
        }
    }
}

/// The PAR answer (RFC 9126 §2.2).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParResponse {
    /// `urn:ietf:params:oauth:request_uri:…`, single use.
    pub request_uri: String,
    /// Seconds it lives.
    pub expires_in: u64,
}

/// A token response (RFC 6749 §5.1, with Grant Management and RAR fields).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TokenResponse {
    /// The DPoP-bound access token.
    pub access_token: Secret,
    /// Always `DPoP`.
    pub token_type: String,
    /// Seconds it lives.
    pub expires_in: u64,
    /// A refresh token, on a code exchange (and maybe on a refresh).
    #[serde(default)]
    pub refresh_token: Option<Secret>,
    /// The granted scope string.
    #[serde(default)]
    pub scope: Option<String>,
    /// The grant, on grant-bearing tokens.
    #[serde(default)]
    pub grant_id: Option<GrantId>,
    /// What was granted.
    #[serde(default)]
    pub authorization_details: Option<Vec<ConnectionDetail>>,
}

/// A grant's state at the connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantStatus {
    /// Usable.
    Active,
    /// The vendor credential stopped working; the user must reconnect.
    NeedsReauth,
}

/// One scope entry of a grant (Grant Management -03 §6.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantScope {
    /// The scope string (space-separated scope values).
    pub scope: String,
}

/// `GET /grants/{id}` (Grant Management -03 §6.4).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grant {
    /// The grant.
    pub grant_id: GrantId,
    /// Its state.
    pub status: GrantStatus,
    /// Granted scopes.
    #[serde(default)]
    pub scopes: Vec<GrantScope>,
    /// What was granted.
    #[serde(default)]
    pub authorization_details: Vec<ConnectionDetail>,
    /// When it was made (NumericDate).
    pub created_at: u64,
    /// When it last changed (NumericDate).
    pub last_updated_at: u64,
}

/// What deleting a grant did at the vendor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VendorRevoke {
    /// The vendor ended the grant.
    Revoked,
    /// Nothing could be sent; the grant may stay alive at the vendor.
    NotRevocable,
    /// The vendor refused or couldn't be reached.
    Failed,
}

/// `DELETE /grants/{id}`'s body.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GrantDeleted {
    /// What happened at the vendor.
    pub vendor_revoke: VendorRevoke,
}

/// A scope a provider offers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeInfo {
    /// The scope.
    pub scope: String,
    /// What it allows.
    pub description: String,
}

/// One catalog entry of `GET /providers`. Fields the connector adds (or
/// still sends from older contracts) are ignored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provider {
    /// Its id: the `<provider>` of its proxy paths.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Absolute public-edge icon URL, used as-is; absent when no icon is supplied.
    #[serde(default)]
    pub icon_url: Option<Url>,
    /// The scopes it offers.
    #[serde(default)]
    pub scopes: Vec<ScopeInfo>,
    /// Whether a grant reaches the vendor's REST API, at
    /// `/proxy/<id>/api/<vendor path>`.
    #[serde(default)]
    pub api: bool,
    /// The vendor MCP servers a grant reaches, by name, each at
    /// `/proxy/<id>/mcp/<server>`.
    #[serde(default)]
    pub mcp: Vec<String>,
}

/// The proxy's own error (an answer marked [`ERROR_HEADER`]), as the
/// connector serializes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServiceError {
    /// No such grant, or not this client's.
    NotFound,
    /// The grant needs the user to reconnect.
    NeedsReauth(String),
    /// The call needs scopes the grant lacks.
    MissingScope {
        /// What it needs.
        needed: Vec<String>,
    },
    /// Paced.
    RateLimited {
        /// How long to wait.
        retry_after_secs: u64,
    },
    /// Bad input; the message is for humans.
    Invalid(String),
    /// The connector or the provider is unavailable.
    Unavailable,
}

/// An OAuth error code (RFC 6749 §5.2, RFC 9449, Grant Management).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthErrorCode {
    /// Malformed.
    InvalidRequest,
    /// The client didn't authenticate.
    InvalidClient,
    /// The code, verifier or refresh token is bad, used, expired or
    /// revoked.
    InvalidGrant,
    /// Not allowed for this client.
    UnauthorizedClient,
    /// Grant type not taken.
    UnsupportedGrantType,
    /// Bad scope.
    InvalidScope,
    /// The DPoP proof was refused.
    InvalidDpopProof,
    /// Retry with the `DPoP-Nonce` given.
    UseDpopNonce,
    /// The grant id can't be used (a replace with another account).
    InvalidGrantId,
    /// The user declined.
    AccessDenied,
    /// The access token is dead.
    InvalidToken,
    /// Any other code.
    #[serde(other)]
    Other,
}

/// An OAuth error answer's body.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OAuthErrorBody {
    /// The code.
    pub error: OAuthErrorCode,
    /// Human text, for the developer: logged (truncated), never shown to
    /// users.
    #[serde(default)]
    pub error_description: Option<String>,
    /// A page about the error: logged (truncated), never shown to users.
    #[serde(default)]
    pub error_uri: Option<String>,
}
