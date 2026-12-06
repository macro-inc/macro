//! The OAuth flow's service: connect sessions and their setup steps, vendor
//! authorization and callbacks, stored grants and their refresh, revocation,
//! and the connect funnel. One [`OAuthService`]; each use case is an
//! `impl OAuthService` block in its own module, re-exported here.

use std::{collections::HashMap, sync::Arc};

use connect_registry::{App, Status};
use url::Url;

use crate::domain::GrantCipher;
use connect_core::domain::{Error, ports::SlackHome};

mod authorize;
mod callback;
mod clients;
mod contexts;
mod disconnect;
mod flow;
mod funnel;
mod grants;
mod models;
mod ports;
mod refresh;
mod session;
mod setup;
mod slack;
mod urls;

pub use callback::CallbackRequest;
pub use clients::{CustomerClientInfo, registration_name};
pub use flow::{ApiKeyRejection, ConnectFailure, ConnectStep, ConnectSubmission};
pub use grants::{
    API_KEY_ISSUER, account_digest, connection_access, connection_access_for, token_user,
};
pub use models::{
    ApiExchange, ApiKeyCheck, ApiKeySetup, Authorization, Client, ConnectedTenant, CreatedSession,
    CustomerAppRecord, CustomerAppSetup, CustomerClientRecord, DeletedGrant, Disconnected,
    DueGrant, LegacyHost, LockedGrantRecord, Metadata, OAuthClientRecord, OAuthState, RefreshError,
    RequiredOrgSetup, RevokeError, SealedSlackBot, Session, SlackInstall, TakenState,
    TenantClientRecord, TenantClientSetup, TenantSetup,
};
pub use ports::{LockedClient, LockedGrant, OAuthProvider, OAuthRepository, PendingConnection};
pub use refresh::{REFRESH_DEADLINE, REFRESH_PATIENCE};
pub use session::set_redirect_origins;
pub use urls::{client_partition, is_client_partition};

/// The OAuth flow's service. Cheap to clone: every part is shared.
#[derive(Clone)]
pub struct OAuthService {
    repository: Arc<dyn OAuthRepository>,
    cipher: Arc<dyn GrantCipher>,
    provider: Arc<dyn OAuthProvider>,
    apps: &'static [App],
    public_url: Url,
    own_apps: Arc<HashMap<String, Client>>,
    retired_own_apps: Arc<HashMap<String, Vec<Client>>>,
    legacy_host: Option<LegacyHost>,
    slack_home: Option<Arc<dyn SlackHome>>,
    whole_grants_shared_with: Option<String>,
}

impl OAuthService {
    /// The service over its repository, grant cipher and vendors' OAuth,
    /// for `apps` at `public_url`, with Connect's own clients by app id.
    pub fn new(
        repository: Arc<dyn OAuthRepository>,
        cipher: Arc<dyn GrantCipher>,
        provider: Arc<dyn OAuthProvider>,
        apps: &'static [App],
        public_url: Url,
        own_apps: HashMap<String, Client>,
    ) -> Self {
        Self {
            repository,
            cipher,
            provider,
            apps,
            public_url,
            own_apps: Arc::new(own_apps),
            retired_own_apps: Arc::default(),
            legacy_host: None,
            slack_home: None,
            whole_grants_shared_with: None,
        }
    }

    /// Names the deployment that uses this one's vendor apps too. A revoke
    /// that ends the vendor user's whole grant (`revokes = "grant"`) would
    /// end that user's connections there, which this one can't see, so a
    /// disconnect here leaves those grants at the vendor. Dev shares
    /// Google's project and Slack's and Meta's apps with prod; Google's
    /// revoke of one refresh token ends every other one the same user gave
    /// the same client (live, 2026-11-18).
    pub fn with_whole_grants_shared_with(mut self, other: Option<String>) -> Self {
        self.whole_grants_shared_with = other;
        self
    }

    /// An app's earlier OAuth clients, by app id: grants they minted refresh
    /// with them until the user consents again on the current one (a vendor
    /// refuses a refresh token sent with another client's credentials).
    pub fn with_retired_own_apps(mut self, retired: HashMap<String, Vec<Client>>) -> Self {
        self.retired_own_apps = Arc::new(retired);
        self
    }

    /// Keeps users' Slack App Homes in step with their connections.
    pub fn with_slack_home(mut self, slack_home: Arc<dyn SlackHome>) -> Self {
        self.slack_home = Some(slack_home);
        self
    }

    /// Keeps a previous public host's callback for the apps whose vendor
    /// knows only that one.
    pub fn with_legacy_host(mut self, legacy_host: Option<LegacyHost>) -> Self {
        self.legacy_host = legacy_host;
        self
    }

    pub(super) fn app(&self, app_id: &str) -> Result<&App, Error> {
        self.apps
            .iter()
            .find(|app| app.id.as_str() == app_id && app.status == Status::Live)
            .ok_or(Error::InvalidRequest("app_not_live"))
    }

    /// This deployment's public URL, without a trailing slash.
    pub fn public_base(&self) -> &str {
        self.public_url.as_str().trim_end_matches('/')
    }

    /// This deployment's public URL's path, without a trailing slash: what
    /// its pages' links start with.
    pub fn public_path(&self) -> &str {
        self.public_url.path().trim_end_matches('/')
    }
}
