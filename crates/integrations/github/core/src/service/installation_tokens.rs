//! Minting installation access tokens scoped to one repository, on a user's
//! behalf.
//!
//! Four steps, and the third is the one that matters:
//!
//! 1. sign a JWT proving we are the App
//! 2. find which installation of the App covers the repository
//! 3. check that installation belongs to the user, or to a team they are on
//! 4. mint a token cut down to that repository and the asked-for permissions
//!
//! Step 3 is not optional. Our App is installed across many accounts and its
//! JWT can mint a token for any of them, so without it a caller could name any
//! repository we can reach and be handed access to it. Step 4 is defence in
//! depth on top: an unscoped installation token covers every repository in the
//! installation, which is more than any single caller needs.
//!
//! This is deliberately its own service rather than a method on
//! [`GithubSyncServiceImpl`](super::GithubSyncServiceImpl). That type needs a
//! document service, a foreign-entity service and a notification ingress;
//! minting a token needs a database handle and an HTTP client, and a caller
//! that only wants a token should not have to construct the rest.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Utc};
use lru::LruCache;
use macro_user_id::user_id::MacroUserIdStr;

use crate::models::{
    GithubAppInstallationSource, GithubError, GithubInstallationAccessToken, app_jwt,
};
use crate::ports::{GithubSyncClient, GithubSyncRepo};

#[cfg(test)]
mod test;

/// The GitHub App tokens are minted for.
#[derive(Clone)]
pub struct InstallationTokenConfig {
    /// The App's client id, which GitHub wants as the JWT's `iss`.
    pub client_id: String,
    /// The App's RSA private key, PEM-encoded.
    pub private_key_pem: String,
}

/// A cached token is reused until this long before GitHub's expiry, so a caller never starts
/// work with one about to lapse.
const TOKEN_REFRESH_MARGIN: chrono::TimeDelta = chrono::TimeDelta::minutes(5);
/// Distinct installation, repository and permission scopes kept at once.
const TOKEN_CACHE_CAPACITY: NonZeroUsize = NonZeroUsize::new(1024).expect("non-zero");

/// What a cached token was minted for. A token is reused only for exactly this scope, so the
/// cache never hands out more access than a fresh mint would.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TokenScope {
    installation: u64,
    /// Lowercased: GitHub owner and repository names are ASCII and case-insensitive.
    owner: String,
    repository: String,
    /// Permission name to level, collapsed exactly as the mint request collapses them (a name
    /// listed twice keeps its last level), so a key always names the access its token has.
    permissions: BTreeMap<String, String>,
}

impl TokenScope {
    fn new(installation: u64, owner: &str, repository: &str, permissions: &[(&str, &str)]) -> Self {
        Self {
            installation,
            owner: owner.to_ascii_lowercase(),
            repository: repository.to_ascii_lowercase(),
            permissions: permissions
                .iter()
                .map(|(permission, level)| ((*permission).to_owned(), (*level).to_owned()))
                .collect(),
        }
    }
}

struct CachedToken {
    token: GithubInstallationAccessToken,
    refresh_at: DateTime<Utc>,
}

/// Mints repository-scoped installation access tokens.
pub struct InstallationTokenService<Installations, Client> {
    config: InstallationTokenConfig,
    installations: Installations,
    client: Client,
    /// Tokens kept for their lifetime, when enabled with
    /// [`InstallationTokenService::with_token_cache`].
    tokens: Option<TokenCache>,
}

/// Minted tokens by scope, and a lock so concurrent misses (a page loading its images at once)
/// mint once instead of once each.
struct TokenCache {
    tokens: Mutex<LruCache<TokenScope, CachedToken>>,
    minting: tokio::sync::Mutex<()>,
}

impl<Installations, Client> InstallationTokenService<Installations, Client>
where
    Installations: GithubSyncRepo,
    Client: GithubSyncClient,
{
    /// Build the service over the App's credentials, the installation records
    /// that say who owns which installation, and a GitHub client.
    pub fn new(
        config: InstallationTokenConfig,
        installations: Installations,
        client: Client,
    ) -> Self {
        Self {
            config,
            installations,
            client,
            tokens: None,
        }
    }

    /// Reuse a minted token for its lifetime, in memory, for the same installation, repository
    /// and permissions. The user's claim on the installation is still checked on every call.
    pub fn with_token_cache(mut self) -> Self {
        self.tokens = Some(TokenCache {
            tokens: Mutex::new(LruCache::new(TOKEN_CACHE_CAPACITY)),
            minting: tokio::sync::Mutex::new(()),
        });
        self
    }

    /// A token for `owner`/`repository`, valid because `macro_user_id` may
    /// reach it.
    ///
    /// Returns [`GithubError::RepositoryUnavailable`] when the App is not
    /// installed on the repository *or* when the installation belongs to
    /// someone the user has no claim to - one answer for both, so the caller
    /// learns nothing about other people's accounts.
    #[tracing::instrument(
        skip(self, permissions),
        err,
        fields(%macro_user_id, owner, repository, token_cache = tracing::field::Empty)
    )]
    pub async fn for_repository(
        &self,
        macro_user_id: &MacroUserIdStr<'_>,
        owner: &str,
        repository: &str,
        permissions: &[(&str, &str)],
    ) -> Result<GithubInstallationAccessToken, GithubError> {
        let jwt = app_jwt(&self.config.client_id, &self.config.private_key_pem)?;

        let installation = self
            .client
            .get_repository_installation(&jwt, owner, repository)
            .await?
            .ok_or_else(|| {
                tracing::warn!(owner, repository, "app is not installed on the repository");
                GithubError::RepositoryUnavailable
            })?;

        self.ensure_reachable(macro_user_id, installation).await?;

        let span = tracing::Span::current();
        let Some(cache) = &self.tokens else {
            span.record("token_cache", "off");
            return self
                .client
                .generate_scoped_installation_access_token(
                    &jwt,
                    installation,
                    repository,
                    permissions,
                )
                .await;
        };
        let scope = TokenScope::new(installation, owner, repository, permissions);
        if let Some(token) = cached_token(&cache.tokens, &scope, Utc::now()) {
            span.record("token_cache", "hit");
            return Ok(token);
        }
        // Whoever held the lock may have minted this scope's token meanwhile.
        let _minting = cache.minting.lock().await;
        if let Some(token) = cached_token(&cache.tokens, &scope, Utc::now()) {
            span.record("token_cache", "hit");
            return Ok(token);
        }
        span.record("token_cache", "miss");
        let now = Utc::now();

        let token = self
            .client
            .generate_scoped_installation_access_token(&jwt, installation, repository, permissions)
            .await?;
        match token.expires_at() {
            Ok(expires_at) if expires_at - TOKEN_REFRESH_MARGIN > now => {
                cache
                    .tokens
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .put(
                        scope,
                        CachedToken {
                            token: token.clone(),
                            refresh_at: expires_at - TOKEN_REFRESH_MARGIN,
                        },
                    );
            }
            // Too close to expiry to reuse, or an expiry we cannot read: use it once.
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(error = ?error, "not caching a token with no readable expiry")
            }
        }
        Ok(token)
    }

    /// The branch names `owner`/`repository` currently has, valid because
    /// `macro_user_id` may reach it.
    ///
    /// Same refusal as [`Self::for_repository`]: a repository the App does
    /// not cover, or one the user has no claim to, is
    /// [`GithubError::RepositoryUnavailable`]. An empty repository has no
    /// branches and is an empty list, not an error.
    #[tracing::instrument(skip(self), err, fields(%macro_user_id, owner, repository))]
    pub async fn branches_for_repository(
        &self,
        macro_user_id: &MacroUserIdStr<'_>,
        owner: &str,
        repository: &str,
    ) -> Result<Vec<String>, GithubError> {
        let token = self
            .for_repository(macro_user_id, owner, repository, &[("contents", "read")])
            .await?;
        self.client
            .list_repository_branches(&token.token, owner, repository)
            .await
    }

    /// Confirm `installation` was installed by this user or by a team they
    /// belong to.
    async fn ensure_reachable(
        &self,
        macro_user_id: &MacroUserIdStr<'_>,
        installation: u64,
    ) -> Result<(), GithubError> {
        let sources = self
            .installations
            .get_installation_sources(&installation.to_string())
            .await
            .map_err(|error| {
                GithubError::Internal(anyhow::anyhow!(
                    "could not read installation sources: {error:?}"
                ))
            })?;

        if user_has_claim(&self.installations, macro_user_id, &sources).await? {
            return Ok(());
        }

        tracing::warn!(
            %macro_user_id,
            installation,
            "refused an installation the user has no claim to"
        );
        Err(GithubError::RepositoryUnavailable)
    }
}

/// The token cached for `scope`, unless it is due for refresh at `now`.
fn cached_token(
    tokens: &Mutex<LruCache<TokenScope, CachedToken>>,
    scope: &TokenScope,
    now: DateTime<Utc>,
) -> Option<GithubInstallationAccessToken> {
    let mut tokens = tokens.lock().unwrap_or_else(PoisonError::into_inner);
    match tokens.get(scope) {
        Some(cached) if cached.refresh_at > now => Some(cached.token.clone()),
        Some(_) => {
            tokens.pop(scope);
            None
        }
        None => None,
    }
}

/// Whether `macro_user_id` may use an installation with these sources: one
/// made for them, or for a team they belong to.
pub(super) async fn user_has_claim<Installations: GithubSyncRepo>(
    installations: &Installations,
    macro_user_id: &MacroUserIdStr<'_>,
    sources: &[GithubAppInstallationSource],
) -> Result<bool, GithubError> {
    // Cheapest first: a personal installation needs no team lookup at all.
    if sources.iter().any(|source| {
        matches!(source, GithubAppInstallationSource::User(user) if user == macro_user_id.as_ref())
    }) {
        return Ok(true);
    }

    let teams = installations
        .get_user_team_ids(macro_user_id.as_ref())
        .await
        .map_err(|error| {
            GithubError::Internal(anyhow::anyhow!("could not read user teams: {error:?}"))
        })?;

    Ok(sources.iter().any(
        |source| matches!(source, GithubAppInstallationSource::Team(team) if teams.contains(team)),
    ))
}
