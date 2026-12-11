//! A live credential for a stored MCP server, for a caller that stamps
//! headers itself rather than dialing through rmcp's client.
//!
//! [`crate::mcp_servers::models::McpServerRecord::connect`] hands rmcp a credential
//! store and lets its transport refresh lazily on the way through. A proxy
//! that only forwards bytes cannot do that - it needs the bearer *now*, as a
//! value - so this is the same refresh-and-persist story, inverted: read the
//! stored grant, hand back its token if it is still good, and otherwise run
//! rmcp's refresh through the same write-through store so the rotated grant
//! lands in the database for whoever reads it next.

use std::sync::Arc;

use integrations_core::served::{OwnerRef, ServedBy};
use oauth2::TokenResponse as _;
use rmcp::transport::auth::AuthError;
use tracing::Instrument as _;
use tracing::field::Empty;

use crate::mcp_servers::models::{McpServerRecord, StoredCredentials};
use crate::mcp_servers::persisting_credential_store::{
    PersistingCredentialStore, forget_refresh_token,
};
use crate::mcp_servers::store::{McpServerHttp, McpServerStore};

#[cfg(test)]
mod test;

/// How long before expiry a stored access token stops being handed out.
///
/// The same margin rmcp's own `get_access_token` applies, so a token this
/// returns is one rmcp would also have used as-is.
const REFRESH_BUFFER_SECS: u64 = 30;

/// What a stored server grant yields right now.
#[derive(Clone, PartialEq, Eq)]
pub enum ServerAccess {
    /// The server was added without connecting an account: it is dialed
    /// bare, exactly as the in-process client dials it.
    Anonymous,
    /// A bearer good for at least [`REFRESH_BUFFER_SECS`] more seconds.
    Bearer(String),
    /// A custom HTTP authentication header (e.g. `X-API-Key: <token>`).
    Header {
        /// Validated lowercase HTTP header name.
        name: http::HeaderName,
        /// Sensitive HTTP header value.
        value: http::HeaderValue,
    },
    /// The stored grant no longer yields a token - expired with no refresh
    /// token, refused on refresh, or an authorization that never finished -
    /// and only the owner re-authorizing can mend it.
    AuthorizationRequired,
}

impl ServerAccess {
    /// The variant as telemetry records it; never the bearer.
    fn kind(&self) -> &'static str {
        match self {
            Self::Anonymous => "anonymous",
            Self::Bearer(_) => "bearer",
            Self::Header { .. } => "header",
            Self::AuthorizationRequired => "authorization_required",
        }
    }
}

impl std::fmt::Debug for ServerAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Anonymous => f.write_str("Anonymous"),
            Self::Bearer(_) => f.write_str("Bearer([REDACTED])"),
            Self::Header { name, .. } => f
                .debug_struct("Header")
                .field("name", name)
                .field("value", &"[REDACTED]")
                .finish(),
            Self::AuthorizationRequired => f.write_str("AuthorizationRequired"),
        }
    }
}

/// Whether `credentials` carry an access token good for at least
/// [`REFRESH_BUFFER_SECS`] more seconds, and that token if so.
///
/// `None` when the token is missing, expired, or about to be. A token whose
/// expiry is unknown - stored before `token_received_at` was tracked, or
/// issued without `expires_in` - counts as good, as it does in rmcp: there is
/// nothing to compare against, and the upstream will say if it is wrong.
pub fn unexpired_access_token(
    credentials: &StoredCredentials,
    now_epoch_secs: u64,
) -> Option<String> {
    let token = credentials.token_response.as_ref()?;
    if let (Some(expires_in), Some(received_at)) =
        (token.expires_in(), credentials.token_received_at)
    {
        let elapsed = now_epoch_secs.saturating_sub(received_at);
        let remaining = expires_in.as_secs().saturating_sub(elapsed);
        if remaining < REFRESH_BUFFER_SECS {
            return None;
        }
    }
    Some(token.access_token().secret().to_owned())
}

/// The credential `record` yields right now, refreshing and persisting the
/// grant through `store` if that is what it takes. `by` names the row in
/// telemetry by opaque ids (source, app, connection, owner hash), never by
/// its URL or owner's email.
///
/// Only the refresh touches the network, and only when the stored token is
/// expired or about to be: rmcp's manager discovers the server's OAuth
/// metadata before it can refresh, and paying that on every call would turn
/// a header lookup into three round trips.
///
/// A refresh the server refuses for good ends the grant: the refresh token
/// is dropped from the row, so the next call answers
/// [`ServerAccess::AuthorizationRequired`] without asking the server again
/// (scheduled runs would otherwise retry a dead grant on every turn).
#[tracing::instrument(
    name = "mcp_oauth.server_access",
    skip_all,
    err,
    fields(
        source = by.source.as_str(),
        source_app = by.app.as_str(),
        connection = %by.connection,
        owner = %OwnerRef::of(&record.user_id),
        client_kind = Empty,
        access = Empty,
    )
)]
pub async fn server_access<S: McpServerStore>(
    record: &McpServerRecord,
    by: &ServedBy,
    http: &impl McpServerHttp,
    store: Arc<S>,
) -> Result<ServerAccess, AuthError> {
    let access = stored_or_refreshed(record, http, store).await?;
    tracing::Span::current().record("access", access.kind());
    Ok(access)
}

async fn stored_or_refreshed<S: McpServerStore>(
    record: &McpServerRecord,
    http: &impl McpServerHttp,
    store: Arc<S>,
) -> Result<ServerAccess, AuthError> {
    if let Some(static_auth) = &record.static_auth {
        tracing::Span::current().record("client_kind", "static_api_key");
        return match static_auth.header_name() {
            None => Ok(ServerAccess::Bearer(static_auth.api_key().to_owned())),
            Some(header_name) => {
                let name = http::HeaderName::from_bytes(header_name.as_bytes())
                    .map_err(|error| AuthError::InternalError(error.to_string()))?;
                let mut value = http::HeaderValue::from_str(static_auth.api_key())
                    .map_err(|error| AuthError::InternalError(error.to_string()))?;
                value.set_sensitive(true);
                Ok(ServerAccess::Header { name, value })
            }
        };
    }

    let Some(credentials) = &record.credentials else {
        return Ok(ServerAccess::Anonymous);
    };
    tracing::Span::current().record("client_kind", OAuthClientKind::of(credentials).as_str());
    if credentials.token_response.is_none() {
        // An authorization that started and never finished: the client is
        // registered but no token was ever exchanged.
        return Ok(ServerAccess::AuthorizationRequired);
    }
    let now = now_epoch_secs();
    if let Some(token) = unexpired_access_token(credentials, now) {
        return Ok(ServerAccess::Bearer(token));
    }
    if !has_refresh_token(credentials) {
        // Expired with nothing to refresh it with: issued without a refresh
        // token, or one a refused refresh already dropped. Asking the
        // server again would only be refused again.
        return Ok(ServerAccess::AuthorizationRequired);
    }
    refresh(record, credentials, http, store, now).await
}

/// Refresh `credentials` through rmcp, writing the rotated grant back to
/// the row, in an `mcp_oauth.refresh` span that says how it went: the
/// `outcome`, the server's RFC 6749 `error_code` when it refused, the
/// `client_kind`, and how long the access token had been expired
/// (`expired_for_secs`: a grant failing for days shows as a large number).
async fn refresh<S: McpServerStore>(
    record: &McpServerRecord,
    credentials: &StoredCredentials,
    http: &impl McpServerHttp,
    store: Arc<S>,
    now: u64,
) -> Result<ServerAccess, AuthError> {
    let kind = OAuthClientKind::of(credentials);
    let span = tracing::info_span!(
        "mcp_oauth.refresh",
        client_kind = kind.as_str(),
        expired_for_secs = expired_for_secs(credentials, now),
        outcome = Empty,
        error_code = Empty,
        otel.status_code = Empty,
    );
    async move {
        let span = tracing::Span::current();
        let manager = async {
            let mut manager = http.authorization_manager(&record.url).await?;
            let credential_store = PersistingCredentialStore::new(record.clone(), store.clone());
            credential_store.seed(credentials.clone()).await?;
            manager.set_credential_store(credential_store);
            manager.initialize_from_store().await?;
            Ok::<_, AuthError>(manager)
        }
        .await;
        let manager = match manager {
            Ok(manager) => manager,
            Err(error) => {
                span.record("outcome", RefreshOutcome::SetupFailed.as_str());
                span.record("otel.status_code", "ERROR");
                return Err(error);
            }
        };

        let (outcome, error_code, result) = match manager.get_access_token().await {
            Ok(token) => (
                RefreshOutcome::Refreshed,
                None,
                Ok(ServerAccess::Bearer(token)),
            ),
            // The refresh token was there and the client is the one it was
            // issued to (the store was seeded from this grant), so this is
            // rmcp's answer to `invalid_grant`. The store has already dropped
            // the refresh token (`on_refresh_token_rejected`).
            Err(AuthError::AuthorizationRequired) => (
                RefreshOutcome::GrantRejected,
                Some(INVALID_GRANT),
                Ok(ServerAccess::AuthorizationRequired),
            ),
            Err(AuthError::TokenRefreshFailed(message)) => {
                let code = oauth_error_code(&message);
                if kind.is_per_grant() && code.is_some_and(refuses_the_client) {
                    // A client registered for this grant alone that the
                    // server no longer knows (`invalid_client: Client not
                    // found`): only signing in again, which registers a new
                    // one, mends it. Macro's shared clients are left alone:
                    // that refusal is an app-wide fault, not this grant's.
                    if let Err(error) = forget_refresh_token(&*store, record, credentials).await {
                        tracing::warn!(
                            error = ?error,
                            "could not drop the refresh token of a grant whose client was refused"
                        );
                    }
                    (
                        RefreshOutcome::ClientRejected,
                        code,
                        Ok(ServerAccess::AuthorizationRequired),
                    )
                } else {
                    (
                        RefreshOutcome::Failed,
                        code,
                        Err(AuthError::TokenRefreshFailed(message)),
                    )
                }
            }
            Err(error) => (RefreshOutcome::Failed, None, Err(error)),
        };

        span.record("outcome", outcome.as_str());
        if let Some(code) = error_code {
            span.record("error_code", code);
        }
        match outcome {
            RefreshOutcome::Refreshed => {}
            RefreshOutcome::GrantRejected | RefreshOutcome::ClientRejected => {
                // Logged once per grant: the refresh token is gone, so the
                // next call stops before the network.
                tracing::warn!(
                    outcome = outcome.as_str(),
                    error_code,
                    client_kind = kind.as_str(),
                    "MCP OAuth refresh refused for good; the owner must sign in again"
                );
            }
            RefreshOutcome::Failed | RefreshOutcome::SetupFailed => {
                span.record("otel.status_code", "ERROR");
            }
        }
        result
    }
    .instrument(span)
    .await
}

/// How a refresh ended, as `mcp_oauth.refresh` records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefreshOutcome {
    /// A new access token, written back to the row.
    Refreshed,
    /// The server refused the refresh token (`invalid_grant`); dropped.
    GrantRejected,
    /// The server refused the grant's own client (`invalid_client`); the
    /// refresh token is dropped.
    ClientRejected,
    /// Discovery or setup before the refresh failed.
    SetupFailed,
    /// Anything else: transient, or a refusal of a shared client. Retried
    /// on the next call.
    Failed,
}

impl RefreshOutcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Refreshed => "refreshed",
            Self::GrantRejected => "grant_rejected",
            Self::ClientRejected => "client_rejected",
            Self::SetupFailed => "setup_failed",
            Self::Failed => "failed",
        }
    }
}

/// Which OAuth client a stored grant was issued to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthClientKind {
    /// A client registered for this grant alone, by dynamic client
    /// registration (RFC 7591): its id is opaque.
    DynamicRegistration,
    /// Macro's Client ID Metadata Document: the id is Macro's HTTPS metadata
    /// URL, one client for every user.
    ClientMetadataDocument,
}

impl OAuthClientKind {
    /// The kind of client `credentials` were issued to.
    pub fn of(credentials: &StoredCredentials) -> Self {
        if url::Url::parse(&credentials.client_id).is_ok_and(|url| url.scheme() == "https") {
            Self::ClientMetadataDocument
        } else {
            Self::DynamicRegistration
        }
    }

    /// The kind as telemetry records it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DynamicRegistration => "dynamic_registration",
            Self::ClientMetadataDocument => "client_metadata_document",
        }
    }

    /// Whether the client belongs to this grant alone, so the server
    /// refusing it ends this grant and no other.
    fn is_per_grant(self) -> bool {
        matches!(self, Self::DynamicRegistration)
    }
}

/// The RFC 6749 refresh refusal rmcp handles itself.
const INVALID_GRANT: &str = "invalid_grant";

/// The RFC 6749 (section 5.2) error codes a token endpoint answers with.
const OAUTH_ERROR_CODES: [&str; 6] = [
    "invalid_request",
    "invalid_client",
    INVALID_GRANT,
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
];

/// The RFC 6749 error code in an rmcp refresh failure's message, which is
/// oauth2's `Server returned error response: <code>[: <description>]`.
/// `None` when the server never answered with one (a network failure, an
/// unparsable body) or answered with a code outside the RFC.
pub fn oauth_error_code(message: &str) -> Option<&'static str> {
    let response = message.strip_prefix("Server returned error response: ")?;
    let code = response.split([':', ' ']).next()?;
    OAUTH_ERROR_CODES.into_iter().find(|known| *known == code)
}

/// Whether `code` refuses the client itself rather than the grant.
fn refuses_the_client(code: &str) -> bool {
    matches!(code, "invalid_client" | "unauthorized_client")
}

/// Whether `credentials` hold a refresh token.
fn has_refresh_token(credentials: &StoredCredentials) -> bool {
    credentials
        .token_response
        .as_ref()
        .is_some_and(|token| token.refresh_token().is_some())
}

/// How long ago the access token in `credentials` expired, when its expiry
/// is known (negative: it is inside the refresh buffer, not yet expired).
fn expired_for_secs(credentials: &StoredCredentials, now_epoch_secs: u64) -> Option<i64> {
    let expires_in = credentials.token_response.as_ref()?.expires_in()?;
    let received_at = i64::try_from(credentials.token_received_at?).ok()?;
    let expires_at = received_at.checked_add(i64::try_from(expires_in.as_secs()).ok()?)?;
    i64::try_from(now_epoch_secs).ok()?.checked_sub(expires_at)
}

/// Seconds since the Unix epoch, now.
pub fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}
