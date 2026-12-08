//! Macro's own MCP server, answered on its own route.
//!
//! Unlike the owner's connected apps, this destination is not resolved from
//! their rows - every session gets it, because every session's owner is a
//! Macro user. What has to be resolved per owner is the credential:
//! `mcp_service` authenticates a *user*, so the proxy exchanges the session
//! owner's identity for a short-lived Macro API token and stamps that. The
//! token also carries the session's bound agent as its signed `agent_id`
//! claim, so the tools write as that agent rather than the generic Macro bot.
//!
//! The exchange is local signing with the same RS256 key
//! `authentication_service` uses - this process holds a key that can
//! impersonate any user at every service accepting Macro API tokens. That
//! custody is the cost of not putting a mint-for-anyone endpoint on the
//! network; what limits the blast radius is that every token minted here is
//! single-user, scoped to the session's owner, and minutes from expiry.

use bot_id::BotId;
use chrono::{DateTime, Duration as ChronoDuration, TimeZone, Utc};
use connectors_core::models::Selection;
use lru::LruCache;
use macro_auth::macro_api_token::{
    EncodeMacroApiTokenArgs, RoutineCascade, RoutineRun, encode_macro_api_token,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::num::NonZeroUsize;
use std::sync::Mutex;
use url::Url;

use agent_egress_core::error::EgressError;
use agent_egress_core::model::{
    BearerToken, McpCaller, McpDestination, McpResolution, UpstreamCall,
};
use agent_egress_core::ports::McpCredentials;
use agent_egress_core::service::log_fault;

#[cfg(test)]
mod test;

/// How long before expiry a cached token stops being handed out. A tool call
/// can stream for a while, and a token that expires mid-call fails it.
const EXPIRY_MARGIN_MINUTES: i64 = 5;

/// Exchange a session owner's identity for a short-lived Macro API token.
///
/// Implementations own the whole exchange - including finding whatever else
/// the minting side needs to know about the owner beyond their id.
pub trait MacroApiTokens: Send + Sync {
    /// A token that acts as `owner`, and nobody else, attributed to `agent`.
    fn mint(
        &self,
        owner: &MacroUserIdStr<'static>,
        agent: BotId,
        session: uuid::Uuid,
    ) -> impl Future<Output = Result<String, EgressError>> + Send;
}

/// Layers Macro's own MCP destination over another resolver.
///
/// [`McpDestination::Macro`] is answered here; everything else passes
/// straight through to `Inner`. The two destinations arrive from different
/// routes, so there is no name for a connected app to collide with.
pub struct WithMacroMcp<Inner, Tokens> {
    inner: Inner,
    tokens: Tokens,
    url: Url,
    /// Whether [`UpstreamCall::bearer_over_local_cleartext`] is permitted.
    /// Set only by a composition root that has checked `ENVIRONMENT=local`.
    local_cleartext: bool,
    /// Keyed by owner, agent, and session: a cached credential cannot attribute
    /// another session's code-mode invocation to this one. Bounded, so
    /// the map cannot grow with every owner ever seen; freshness still comes
    /// from each token's own expiry, never from cache residency.
    cached: Mutex<LruCache<(MacroUserIdStr<'static>, BotId, uuid::Uuid), CachedToken>>,
}

/// How many owners' tokens are kept at once. Far past any real concurrency;
/// the bound exists so entries for owners who never come back are eventually
/// evicted instead of holding expired credentials forever.
const CACHE_CAPACITY: usize = 1024;

#[derive(Clone)]
struct CachedToken {
    token: String,
    expires_at: DateTime<Utc>,
}

impl<Inner, Tokens> WithMacroMcp<Inner, Tokens>
where
    Inner: McpCredentials,
    Tokens: MacroApiTokens,
{
    /// Wrap `inner`, answering [`McpDestination::Macro`] at `url` with tokens
    /// from `tokens`.
    ///
    /// `local_cleartext` permits an `http` URL, and the caller must gate it on
    /// `ENVIRONMENT=local` - it exists for the one destination that never
    /// leaves the machine, the local stack's own `mcp-service` across the
    /// compose bridge. Refused here, at boot, rather than at the first tool
    /// call: a deployed environment with a cleartext URL is misconfigured,
    /// not unlucky.
    pub fn new(
        inner: Inner,
        tokens: Tokens,
        url: Url,
        local_cleartext: bool,
    ) -> Result<Self, EgressError> {
        if url.scheme() != "https" && !local_cleartext {
            return Err(EgressError::InsecureUpstream(url));
        }

        Ok(Self {
            inner,
            tokens,
            url,
            local_cleartext,
            cached: Mutex::new(LruCache::new(
                NonZeroUsize::new(CACHE_CAPACITY).expect("a nonzero capacity"),
            )),
        })
    }

    async fn token(
        &self,
        owner: &MacroUserIdStr<'static>,
        agent: BotId,
        session: uuid::Uuid,
    ) -> Result<String, EgressError> {
        let key = (owner.clone(), agent, session);
        {
            let mut cached = self.cached.lock().expect("token cache poisoned");
            match usable(cached.get(&key).cloned()) {
                Some(live) => {
                    tracing::debug!(%owner, "macro api token cache hit");
                    return Ok(live.token);
                }
                // A stale entry is evicted now rather than on capacity
                // pressure: there is no reason to keep a dead credential.
                None => {
                    let expired = cached.pop(&key).is_some();
                    tracing::debug!(%owner, expired, "macro api token cache miss; minting");
                }
            }
        }

        let token = self.tokens.mint(owner, agent, session).await?;
        let expires_at = token_expiry(&token)?;
        self.cached.lock().expect("token cache poisoned").put(
            key,
            CachedToken {
                token: token.clone(),
                expires_at,
            },
        );

        Ok(token)
    }
}

impl<Inner, Tokens> McpCredentials for WithMacroMcp<Inner, Tokens>
where
    Inner: McpCredentials,
    Tokens: MacroApiTokens,
{
    // No `err`: the caller answers a refusal (the proxy logs it at `info`),
    // so only a fault is logged here, and the inner resolver logs its own.
    #[tracing::instrument(skip_all, fields(?caller, ?destination))]
    async fn resolve(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
        selection: &Selection,
        destination: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        // Macro's own server is every session's, whatever its agent selected.
        if *destination != McpDestination::Macro {
            return self
                .inner
                .resolve(owner, caller, selection, destination)
                .await;
        }
        self.resolve_macro(owner, caller)
            .await
            .inspect_err(log_fault)
    }
}

impl<Inner, Tokens> WithMacroMcp<Inner, Tokens>
where
    Inner: McpCredentials,
    Tokens: MacroApiTokens,
{
    /// Macro's own server, for a session's agent.
    async fn resolve_macro(
        &self,
        owner: &MacroUserIdStr<'static>,
        caller: McpCaller,
    ) -> Result<McpResolution, EgressError> {
        let McpCaller::Session { agent, session } = caller else {
            return Err(EgressError::Unroutable(
                "Macro's own MCP server is reached only from an agent session".into(),
            ));
        };

        let token = BearerToken::new(self.token(owner, agent, session.as_uuid()).await?);
        // Every session has Macro's own server; there is no grant to lack.
        let call = if self.local_cleartext && self.url.scheme() != "https" {
            UpstreamCall::bearer_over_local_cleartext(self.url.clone(), token)
        } else {
            UpstreamCall::bearer(self.url.clone(), token)?
        };
        Ok(McpResolution::Connected(call))
    }
}

/// A cached token, if it will still be valid long enough to be worth using.
fn usable(cached: Option<CachedToken>) -> Option<CachedToken> {
    let cached = cached?;
    let deadline = Utc::now() + ChronoDuration::minutes(EXPIRY_MARGIN_MINUTES);
    (cached.expires_at > deadline).then_some(cached)
}

/// When a freshly minted token expires, read off its own `exp` claim.
///
/// Read *unverified*, deliberately: this process signed the token itself
/// moments ago, and it only needs the timestamp to schedule a re-mint -
/// `mcp_service` is what verifies the signature before anything acts on the
/// token.
fn token_expiry(token: &str) -> Result<DateTime<Utc>, EgressError> {
    use base64::Engine;

    let unreadable = |detail: &str| {
        EgressError::Upstream(rootcause::report!(
            "minted Macro API token is unreadable: {detail}"
        ))
    };

    let payload = token
        .split('.')
        .nth(1)
        .ok_or_else(|| unreadable("not a three-part JWT"))?;
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| unreadable("payload is not base64url"))?;

    #[derive(serde::Deserialize)]
    struct Claims {
        exp: i64,
    }
    let claims: Claims =
        serde_json::from_slice(&payload).map_err(|_| unreadable("payload has no exp claim"))?;

    Utc.timestamp_opt(claims.exp, 0)
        .single()
        .ok_or_else(|| unreadable("exp is not a timestamp"))
}

/// Mints tokens by signing them here, with the same key
/// `authentication_service` signs with.
///
/// Inline rather than a call to the auth service's mint endpoint: minting is
/// one signature over facts this process can read itself, the shared
/// `macro_auth` vocabulary exists exactly so key-holders sign locally (the
/// document-permission JWT follows the same pattern), and this process is
/// already the credential concentrator - it holds the GitHub App key and the
/// Pipedream project token on the same terms. The key can act as any user
/// wherever Macro API tokens are accepted, which is why everything minted
/// here is short-lived and names only the one owner the grant did.
pub struct MacroApiTokenSigner {
    pool: sqlx::PgPool,
    issuer: String,
    private_key: String,
    /// Where a session's routine cascade is read, so the tokens its
    /// sandbox's MCP calls carry sign it.
    cascades: Option<std::sync::Arc<dyn agent_session_core::cascades::SessionCascades>>,
}

/// How long a minted token lives. Short on purpose - the cache re-mints
/// freely - so a token that leaks out of a response somewhere is stale before
/// anyone can do much with it.
pub const MINTED_TOKEN_LIFETIME_SECONDS: usize = 900;

impl MacroApiTokenSigner {
    /// Build the signer over the database holding user rows, the token
    /// issuer, and the RSA signing key.
    pub fn new(
        pool: sqlx::PgPool,
        issuer: impl Into<String>,
        private_key: impl Into<String>,
    ) -> Self {
        Self {
            pool,
            issuer: issuer.into(),
            private_key: private_key.into(),
            cascades: None,
        }
    }

    /// Sign a session's routine cascade on the tokens minted for it
    /// ([`MacroApiTokens::mint`]), read through `cascades`.
    #[must_use]
    pub fn with_session_cascades(
        mut self,
        cascades: std::sync::Arc<dyn agent_session_core::cascades::SessionCascades>,
    ) -> Self {
        self.cascades = Some(cascades);
        self
    }
}

impl MacroApiTokenSigner {
    /// Mint a fresh owner token with a bounded lifetime for a short execution.
    #[tracing::instrument(skip_all, err, fields(%owner))]
    pub async fn mint_for(
        &self,
        owner: &MacroUserIdStr<'static>,
        lifetime_seconds: usize,
    ) -> Result<String, EgressError> {
        self.mint_for_agent(owner, lifetime_seconds, AgentMint::default())
            .await
    }

    /// Mint an owner credential with signed agent attribution for SDK messages,
    /// the client label (`agent_via`) the agent's posts are shown under, and
    /// the code-mode correlation it acts for with that session's scope, and
    /// the routine run's cascade the session is part of, if a run opened it
    /// (never its routine: the session's spend stays the session's).
    #[tracing::instrument(skip_all, err, fields(
        agent_id = ?mint.agent_id,
        agent_via = ?mint.agent_via,
        routine_cascade_id = ?mint.cascade.map(|cascade| cascade.id),
    ))]
    pub async fn mint_for_agent(
        &self,
        owner: &MacroUserIdStr<'static>,
        lifetime_seconds: usize,
        mint: AgentMint,
    ) -> Result<String, EgressError> {
        let AgentMint {
            agent_id,
            agent_via,
            agent_session_id,
            correlation,
            cascade,
        } = mint;
        let claims = SignedClaims {
            agent_id,
            agent_via,
            agent_session_id,
            agent_correlation_id: correlation.map(|correlation| correlation.id),
            agent_scope: correlation.and_then(|correlation| correlation.scope),
            routine_id: None,
            routine_run: None,
            routine_cascade: cascade,
        };
        self.sign(owner, lifetime_seconds, claims).await
    }

    /// Mint an owner credential for one run of `routine_id`, signed with that
    /// routine so the events its writes produce never trigger routines, and
    /// with `run` so the AI it spends is attributed to that run; a dry run
    /// has none. `agent_id` attributes writes to an agent; `None` writes as
    /// the owner. `scope` narrows it, as for a dry run
    /// (`SessionScope::DryRun`), which every service that accepts it then
    /// enforces. `cascade` is the run's chain, so what its writes trigger
    /// knows which run started it; a dry run has none.
    #[tracing::instrument(skip_all, err, fields(
        agent_id = ?mint.agent_id,
        routine_id = %mint.routine_id,
        routine_run_id = ?mint.run.map(|run| run.run_id),
        routine_cascade_id = ?mint.cascade.map(|cascade| cascade.id),
        scope = ?mint.scope,
    ))]
    pub async fn mint_for_routine(
        &self,
        owner: &MacroUserIdStr<'static>,
        lifetime_seconds: usize,
        mint: RoutineMint,
    ) -> Result<String, EgressError> {
        let RoutineMint {
            agent_id,
            routine_id,
            run,
            cascade,
            scope,
        } = mint;
        let claims = SignedClaims::routine(agent_id, routine_id, run, cascade, scope);
        self.sign(owner, lifetime_seconds, claims).await
    }

    async fn sign(
        &self,
        owner: &MacroUserIdStr<'static>,
        lifetime_seconds: usize,
        claims: SignedClaims,
    ) -> Result<String, EgressError> {
        if !(1..=MINTED_TOKEN_LIFETIME_SECONDS).contains(&lifetime_seconds) {
            return Err(EgressError::Internal(rootcause::report!(
                "invalid token lifetime"
            )));
        }
        // The claims name the owner three ways - the FusionAuth root id, the
        // Macro user id, and their organization - and the session row only
        // carries the second, so the rest is read off their `User` row. An
        // owner with no row is a session created wrong, which is ours to fix,
        // not something the sandbox can retry its way out of.
        let (fusion_root_id, macro_user_id) =
            macro_db_client::user::get::get_user_macro_user_id_and_id_by_email(
                &self.pool,
                owner.email_str(),
            )
            .await
            .map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "session owner has no user row to mint a token for: {error}"
                ))
            })?;
        let organization_id = macro_db_client::user::get_user_organization::get_user_organization(
            self.pool.clone(),
            &macro_user_id,
        )
        .await
        .map_err(|error| {
            EgressError::Internal(rootcause::report!(
                "could not read the session owner's organization: {error}"
            ))
        })?;

        encode_macro_api_token(claims.token_args(
            fusion_root_id.to_string(),
            macro_user_id,
            organization_id,
            self.issuer.clone(),
            self.private_key.clone(),
            lifetime_seconds,
        ))
        .map_err(|error| {
            EgressError::Internal(rootcause::report!(
                "could not sign a Macro API token: {error}"
            ))
        })
    }
}

/// What an agent's credential signs ([`MacroApiTokenSigner::mint_for_agent`]).
#[derive(Clone, Debug, Default)]
pub struct AgentMint {
    /// The agent its writes are attributed to; `None` writes as the owner.
    pub agent_id: Option<macro_uuid::Uuid>,
    /// The client label the agent's posts are shown under.
    pub agent_via: Option<String>,
    /// The agent session it acts for.
    pub agent_session_id: Option<uuid::Uuid>,
    /// The code-mode correlation it acts for, with that session's scope.
    pub correlation: Option<SignedCorrelation>,
    /// The routine run's cascade the session is part of, if a run opened it.
    pub cascade: Option<agent_attribution::Cascade>,
}

/// What a routine run's credential signs
/// ([`MacroApiTokenSigner::mint_for_routine`]).
#[derive(Clone, Debug)]
pub struct RoutineMint {
    /// The agent its writes are attributed to; `None` writes as the owner.
    pub agent_id: Option<macro_uuid::Uuid>,
    /// The routine, so the events its writes produce never trigger routines.
    pub routine_id: macro_uuid::Uuid,
    /// The run, so the AI it spends is attributed to it; a dry run has none.
    pub run: Option<RoutineRun>,
    /// The run's chain; a dry run has none.
    pub cascade: Option<agent_attribution::Cascade>,
    /// Narrows the credential, as for a dry run.
    pub scope: Option<agent_attribution::scope::SessionScope>,
}

/// The code-mode correlation a credential acts for, and the narrower scope
/// of its session, which every service accepting the credential enforces.
#[derive(Clone, Copy, Debug)]
pub struct SignedCorrelation {
    /// The correlation's id (`agent_correlation_id`).
    pub id: uuid::Uuid,
    /// The session's scope (`agent_scope`), if narrower than its person's access.
    pub scope: Option<agent_attribution::scope::SessionScope>,
}

/// The optional claims a minted token signs besides the owner.
#[derive(Debug, PartialEq)]
struct SignedClaims {
    agent_id: Option<macro_uuid::Uuid>,
    agent_via: Option<String>,
    agent_session_id: Option<uuid::Uuid>,
    agent_correlation_id: Option<uuid::Uuid>,
    agent_scope: Option<agent_attribution::scope::SessionScope>,
    routine_id: Option<macro_uuid::Uuid>,
    routine_run: Option<RoutineRun>,
    routine_cascade: Option<agent_attribution::Cascade>,
}

impl SignedClaims {
    /// What a routine run's token signs: its routine, run and cascade, its
    /// agent if any, and its scope if narrower.
    fn routine(
        agent_id: Option<macro_uuid::Uuid>,
        routine_id: macro_uuid::Uuid,
        run: Option<RoutineRun>,
        cascade: Option<agent_attribution::Cascade>,
        scope: Option<agent_attribution::scope::SessionScope>,
    ) -> Self {
        Self {
            agent_id,
            agent_via: None,
            agent_session_id: None,
            agent_correlation_id: None,
            agent_scope: scope,
            routine_id: Some(routine_id),
            routine_run: run,
            routine_cascade: cascade,
        }
    }

    /// The token these claims sign for the user its other arguments name,
    /// issued by `issuer` under `private_key`, living `expiry_seconds`.
    fn token_args(
        self,
        fusionauth_id: String,
        macro_user_id: String,
        organization_id: Option<i32>,
        issuer: String,
        private_key: String,
        expiry_seconds: usize,
    ) -> EncodeMacroApiTokenArgs {
        EncodeMacroApiTokenArgs {
            fusionauth_id,
            macro_user_id,
            organization_id,
            issuer,
            private_key,
            expiry_seconds,
            agent_id: self.agent_id,
            agent_via: self.agent_via,
            agent_correlation_id: self.agent_correlation_id,
            agent_session_id: self.agent_session_id,
            routine_id: self.routine_id,
            routine_run: self.routine_run,
            routine_cascade: self.routine_cascade.map(|cascade| RoutineCascade {
                id: cascade.id,
                run_id: cascade.run_id,
                path: cascade.path.as_slice().to_vec(),
            }),
            agent_scope: self.agent_scope.map(|scope| scope.as_str().to_owned()),
            // Only the authentication service signs an artifact's credential.
            artifact_id: None,
        }
    }
}

impl MacroApiTokens for MacroApiTokenSigner {
    async fn mint(
        &self,
        owner: &MacroUserIdStr<'static>,
        agent: BotId,
        session: uuid::Uuid,
    ) -> Result<String, EgressError> {
        // The cache is keyed by session, so this is read once per session's
        // token, not per call.
        let cascade = match &self.cascades {
            Some(cascades) => cascades.cascade(session).await.map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "could not read a session's routine cascade: {error}"
                ))
            })?,
            None => None,
        };
        self.mint_for_agent(
            owner,
            MINTED_TOKEN_LIFETIME_SECONDS,
            AgentMint {
                agent_id: Some(agent.as_uuid()),
                agent_session_id: Some(session),
                cascade,
                ..AgentMint::default()
            },
        )
        .await
    }
}
