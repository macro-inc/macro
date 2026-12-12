//! What the native and custom sources share over the `mcp_servers` rows: a
//! user's rows, one row as a connection dialed with its own grant, starting
//! and redeeming a sign-in with Macro's OAuth client, and changing or
//! deleting a row. Which rows are whose is the caller's call
//! ([`crate::overlays::Overlays::is_built_in`]); GitHub's row is never one
//! here (it only stores the account link's toggle and name).

use crate::guarded_http::McpHttp;
use crate::mcp_servers::models::{McpServer, McpServerRecord, StoredCredentials, is_github};
use crate::mcp_servers::server_access::{
    ServerAccess, now_epoch_secs, server_access, unexpired_access_token,
};
use crate::mcp_servers::store::{McpConnector, McpServerStore, OAuthClient};
use integrations_core::models::{
    ConnectRedirect, ConnectStep, ConnectorKey, ServerAuth, ServerUrl, StaticServerAuth, Upstream,
};
use integrations_core::ports::{GrantState, SourceRefusal};
use integrations_core::served::{ConnectionRef, ServedBy};
use integrations_core::serving::SourceAppId;
use integrations_core::source::{
    ConnectionChange, Dialed, Finished, McpConnection, Removal, SourceConnection, SourceId, UserId,
};
use oauth2::TokenResponse as _;
use rmcp::transport::auth::AuthError;
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use std::sync::Arc;
use url::Url;

/// A source's view of the `mcp_servers` rows: the store, the OAuth client
/// signing in to them, and the client dialing them, under the source's id.
pub struct ServerRows<S, O> {
    source: SourceId,
    store: Arc<S>,
    oauth: Arc<O>,
    http: McpHttp,
}

impl<S, O> ServerRows<S, O>
where
    S: McpServerStore,
    O: OAuthClient,
    anyhow::Error: From<S::Err>,
{
    /// The rows in `store` as `source` serves them, signed in to through
    /// `oauth` and dialed through `http`.
    pub fn new(source: SourceId, store: Arc<S>, oauth: Arc<O>, http: McpHttp) -> Self {
        Self {
            source,
            store,
            oauth,
            http,
        }
    }

    /// The store the rows are in.
    pub fn store(&self) -> &Arc<S> {
        &self.store
    }

    /// The client the rows are dialed through.
    pub fn http(&self) -> &McpHttp {
        &self.http
    }

    /// The user's rows with their normalized address, leaving out rows whose
    /// URL does not parse and GitHub's, which the account link owns.
    pub async fn rows(&self, user: &UserId) -> Result<Vec<(ServerUrl, McpServerRecord)>, Report> {
        let rows = self
            .store
            .list(user)
            .await
            .map_err(|error| anyhow::Error::from(error).into_rootcause())?;

        Ok(rows
            .into_iter()
            .filter_map(|record| match ServerUrl::parse(&record.url) {
                Ok(url) => Some((url, record)),
                Err(error) => {
                    tracing::warn!(error = ?error, "skipping an MCP server whose URL does not parse");
                    None
                }
            })
            .filter(|(url, _)| !is_github(url))
            .collect())
    }

    /// The user's row at `url`, in whichever spelling it was stored.
    pub async fn row_at(
        &self,
        user: &UserId,
        url: &ServerUrl,
    ) -> Result<Option<McpServerRecord>, Report> {
        Ok(self
            .rows(user)
            .await?
            .into_iter()
            .find(|(held, _)| held == url)
            .map(|(_, record)| record))
    }

    /// The row at `url` as a connection keyed by its address, to `apps`
    /// (the built-in apps at that address; none for a server added by URL).
    pub fn connection(
        &self,
        url: ServerUrl,
        record: McpServerRecord,
        apps: Vec<SourceAppId>,
    ) -> SourceConnection<McpServer> {
        let id = ConnectionRef::of_user_server(&record.user_id, url.as_str());
        let by = self.served_by(id.clone(), &url, apps.first());
        let key = ConnectorKey::Server(url);
        let grant = grant(
            record.credentials.as_ref(),
            record.static_auth.as_ref(),
            now_epoch_secs(),
        );
        let auth = if apps.is_empty() {
            Some(match &record.static_auth {
                Some(static_auth) => static_auth.metadata(),
                None => ServerAuth::OAuth,
            })
        } else {
            None
        };
        SourceConnection {
            integration: None,
            id,
            key: key.clone(),
            apps,
            name: record.server_name.clone(),
            icon: None,
            enabled: record.enabled,
            grant,
            auth,
            mcp: Some(Arc::new(StoredMcp {
                key,
                by,
                record,
                http: self.http.clone(),
                store: self.store.clone(),
            })),
            api: None,
        }
    }

    /// Start signing `user` in to the server at `url` through its OAuth
    /// authorization server. The row need not exist yet: redeeming the
    /// redirect stores it, under the host's name if it was never added.
    pub async fn sign_in(&self, user: &UserId, url: &ServerUrl) -> Result<ConnectStep, Report> {
        self.sign_in_inner(user, url, false).await
    }

    /// Like [`sign_in`](Self::sign_in), for a user-added custom server outside
    /// Macro's built-in directory: non-transient OAuth discovery or
    /// registration refusals become [`SourceRefusal::OAuthNotSupported`] so
    /// callers can direct the user to static API-key authentication.
    pub async fn sign_in_custom(
        &self,
        user: &UserId,
        url: &ServerUrl,
    ) -> Result<ConnectStep, Report> {
        self.sign_in_inner(user, url, true).await
    }

    async fn sign_in_inner(
        &self,
        user: &UserId,
        url: &ServerUrl,
        map_oauth_not_supported: bool,
    ) -> Result<ConnectStep, Report> {
        if is_github(url) {
            return Err(SourceRefusal::Unsupported(ConnectorKey::Server(url.clone())).into());
        }
        let (server_url, server_name) = match self.row_at(user, url).await? {
            Some(record) => (record.url, record.server_name),
            None => (url.to_string(), default_name(url)),
        };
        let authorization_url = self
            .oauth
            .start_authorization(user, &server_url, &server_name)
            .await
            .map_err(|error| {
                if map_oauth_not_supported && is_oauth_not_supported(&error) {
                    tracing::info!(error = ?error, "MCP server does not support OAuth sign-in");
                    Report::from(SourceRefusal::OAuthNotSupported)
                } else {
                    error.into_rootcause()
                }
            })?;

        Ok(ConnectStep::OpenUrl(Url::parse(&authorization_url)?))
    }

    /// Redeem a sign-in redirect when its flow is to a server `owns` accepts
    /// and the caller may finish it (`may_finish`: `None` on the public
    /// callback). Anything else is answered `None` and left pending, so the
    /// source whose flow it is can still redeem it.
    pub async fn finish_redirect(
        &self,
        redirect: &ConnectRedirect,
        may_finish: Option<&[UserId]>,
        owns: impl FnOnce(&ServerUrl) -> bool,
    ) -> Result<Option<Finished>, Report> {
        // Look before redeeming: another source's flow, or one for an account
        // the caller doesn't manage, is left untouched.
        let Some(pending) = self
            .oauth
            .pending_sign_in(&redirect.state)
            .await
            .into_rootcause()?
        else {
            return Ok(None);
        };
        if !ServerUrl::parse(&pending.server_url).is_ok_and(|url| owns(&url)) {
            return Ok(None);
        }
        if may_finish.is_some_and(|allowed| !allowed.contains(&pending.user)) {
            tracing::warn!(
                "a sign-in redirect came back for an account the caller may not finish it for"
            );
            return Ok(None);
        }
        if let Some(error) = &redirect.error {
            return Err(SourceRefusal::RefusedConnect(error.clone()).into());
        }
        let Some(code) = &redirect.code else {
            return Err(SourceRefusal::RefusedConnect("no authorization code".to_owned()).into());
        };

        let record = self
            .oauth
            .exchange_authorization_code(code, &redirect.state)
            .await
            .into_rootcause()?;
        let url = ServerUrl::parse(&record.url)?;
        Ok(Some(Finished {
            user: record.user_id,
            key: ConnectorKey::Server(url),
        }))
    }

    /// Whether the user's row at `url` holds a grant: a sign-in to it came
    /// back, or it has static API-key authentication.
    pub async fn signed_in(&self, user: &UserId, url: &ServerUrl) -> Result<bool, Report> {
        Ok(self
            .row_at(user, url)
            .await?
            .is_some_and(|record| record.credentials.is_some() || record.static_auth.is_some()))
    }

    /// Toggle, rename, or update static auth on the user's row at `url`, saved
    /// in the spelling it was stored under.
    pub async fn update(
        &self,
        user: &UserId,
        url: &ServerUrl,
        change: &ConnectionChange,
    ) -> Result<(), Report> {
        let mut record = self
            .row_at(user, url)
            .await?
            .ok_or_else(|| SourceRefusal::NotFound(ConnectorKey::Server(url.clone())))?;
        match change {
            ConnectionChange::Enabled(enabled) => record.enabled = *enabled,
            ConnectionChange::Name(name) => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(SourceRefusal::EmptyName.into());
                }
                name.clone_into(&mut record.server_name);
            }
            ConnectionChange::StaticAuth(Some(static_auth)) => {
                record.static_auth = Some(static_auth.clone());
                record.credentials = None;
            }
            ConnectionChange::StaticAuth(None) => {
                return self
                    .store
                    .clear_static_auth(user, &record.url)
                    .await
                    .map_err(|error| anyhow::Error::from(error).into_rootcause());
            }
        }
        self.store
            .save(&record)
            .await
            .map_err(|error| anyhow::Error::from(error).into_rootcause())
    }

    /// Delete the user's row at `url` and the grant it holds: the grant
    /// lives only in the row, with no provider to revoke it at. Removing a
    /// server the user does not hold succeeds.
    pub async fn remove(&self, user: &UserId, url: &ServerUrl) -> Result<Removal, Report> {
        if let Some(record) = self.row_at(user, url).await? {
            self.store
                .delete(user, &record.url)
                .await
                .map_err(|error| anyhow::Error::from(error).into_rootcause())?;
        }
        Ok(Removal { revocation: None })
    }

    /// Who serves a stored server: this source, the built-in app at its
    /// address (a server added by URL: its host), and the row, by a hash of
    /// its owner and address (the row has no id, and the URL is never
    /// recorded).
    fn served_by(
        &self,
        connection: ConnectionRef,
        url: &ServerUrl,
        app: Option<&SourceAppId>,
    ) -> ServedBy {
        let app = app.cloned().unwrap_or_else(|| {
            Url::parse(url.as_str())
                .ok()
                .and_then(|parsed| parsed.host_str().map(crate::served_app))
                .unwrap_or_else(SourceAppId::unknown)
        });
        ServedBy::new(self.source, app, connection)
    }
}

/// One stored server, dialed with its own grant.
struct StoredMcp<S> {
    key: ConnectorKey,
    by: ServedBy,
    record: McpServerRecord,
    http: McpHttp,
    store: Arc<S>,
}

#[async_trait::async_trait]
impl<S: McpServerStore> McpConnection<McpServer> for StoredMcp<S> {
    /// An in-process connect: rmcp refreshes the grant lazily and the
    /// rotated grant is written back to the row.
    async fn dial(&self) -> Result<Vec<Dialed<McpServer>>, Report> {
        let server = self
            .record
            .connect(&self.http, self.store.clone())
            .await
            .map_err(|error| {
                if matches!(
                    error.downcast_ref::<AuthError>(),
                    Some(AuthError::AuthorizationRequired)
                ) {
                    SourceRefusal::NeedsReauth(self.key.clone()).into()
                } else {
                    error.into_rootcause()
                }
            })?;
        Ok(vec![Dialed {
            server: None,
            session: self.by.clone().serve(server),
        }])
    }

    /// The stored credential (static API key or OAuth bearer, refreshed and
    /// written back first if about to expire); no credential for a server
    /// added without auth.
    async fn upstream(&self) -> Result<Upstream, Report> {
        let url = Url::parse(&self.record.url)?;
        let access = server_access(&self.record, &self.by, &self.http, self.store.clone()).await?;
        let mut headers = http::HeaderMap::new();
        let bearer = match access {
            ServerAccess::Anonymous => None,
            ServerAccess::Bearer(token) => Some(token),
            ServerAccess::Header { name, value } => {
                headers.insert(name, value);
                None
            }
            ServerAccess::AuthorizationRequired => {
                return Err(SourceRefusal::NeedsReauth(self.key.clone()).into());
            }
        };
        Ok(Upstream::new(url, bearer, headers, self.by.clone()))
    }
}

/// What a row's stored credentials hold, from what the row itself shows:
/// no network call, so a refresh token the server has since revoked still
/// reads as working until a dial or the proxy finds out (a refusal then drops
/// the refresh token, see [`server_access`]). Dead is what the proxy would
/// answer "authorization required" for without asking the server: a sign-in
/// that never finished, or an expired token with no refresh token.
pub fn grant(
    credentials: Option<&StoredCredentials>,
    static_auth: Option<&StaticServerAuth>,
    now_epoch_secs: u64,
) -> GrantState {
    if static_auth.is_some() {
        return GrantState::Working;
    }
    let Some(credentials) = credentials else {
        return GrantState::Missing;
    };
    let Some(token) = &credentials.token_response else {
        return GrantState::Dead;
    };
    if unexpired_access_token(credentials, now_epoch_secs).is_none()
        && token.refresh_token().is_none()
    {
        return GrantState::Dead;
    }

    GrantState::Working
}

/// Whether an OAuth start error means the server does not support OAuth
/// discovery or dynamic client registration (e.g. returns 401/404 on
/// `/.well-known/oauth-*` or `/register` because it expects a static API key).
/// Transient network / 5xx / 429 discovery failures (`DiscoveryRequestFailed`)
/// are intentionally excluded so outages are not misreported as unsupported.
fn is_oauth_not_supported(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<AuthError>(),
        Some(
            AuthError::NoAuthorizationSupport
                | AuthError::MetadataError(_)
                | AuthError::ProtectedResourceMetadataInvalid { .. }
                | AuthError::AuthorizationServersUnavailable { .. }
                | AuthError::RegistrationFailed(_)
                | AuthError::PkceUnsupported
                | AuthError::AuthorizationRequired
        )
    )
}

/// The name a server signed in to before it was added goes by: its host.
fn default_name(url: &ServerUrl) -> String {
    Url::parse(url.as_str())
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_string())
}
