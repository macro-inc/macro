//! Turning the token a sandbox presents into the session row it stands for.
//!
//! One lookup, and it is the whole check. The token asserts nothing on its own
//! - it is 256 bits of randomness - so what a request may do is read off the
//! row it is stored against rather than out of the token: the owner whose
//! credentials it spends, the repository its git traffic is pinned to, and
//! whether the session is still open.
//!
//! That is what makes revocation real. A signed token has to be outlived or
//! denied by a second check; a token that is only a key into a table stops
//! working the moment the row does.
//!
//! What is stored is the token's SHA-256 digest, never the token, so a database
//! dump yields nothing that can be presented. Looking the row up *by* that
//! digest also keeps the comparison in the index rather than in a Rust `==`
//! over secret-derived bytes.

use agent_session_core::model::AgentSession;
use agent_session_core::ports::AgentSessionRepo;
use model_owner::Owner;
use {
    agent_session_core::credentials::authenticate_session,
    agent_session_core::credentials::open_session, agent_session_core::error::AgentSessionError,
};

use agent_egress_core::error::EgressError;
use agent_egress_core::model::{
    AgentSessionId, McpServerListing, McpServerSlug, RepoSlug, SessionGrant, SessionToken,
    agent_selection,
};
use agent_egress_core::ports::SessionAuthority;
use agent_egress_core::service::mark_fault;

/// Resolves a presented session token to its session by the digest stored
/// against that session, then checks the session is still open.
pub struct StoredTokenSessionAuthority<Sessions> {
    sessions: Sessions,
}

impl<Sessions> StoredTokenSessionAuthority<Sessions>
where
    Sessions: AgentSessionRepo,
{
    /// Build the authority over the session repository.
    pub fn new(sessions: Sessions) -> Self {
        Self { sessions }
    }
}

impl<Sessions> SessionAuthority for StoredTokenSessionAuthority<Sessions>
where
    Sessions: AgentSessionRepo,
{
    // No `err`, at any level: an event carrying the error marks the span as an
    // error, and a closed or unknown session is a refusal the proxy logs. A
    // fault still marks this span (`mark_fault`), for the paths that only warn.
    #[tracing::instrument(skip_all, fields(otel.status_code = tracing::field::Empty))]
    async fn authorize(&self, token: &SessionToken) -> Result<SessionGrant, EgressError> {
        let granted = match authenticate_session(&self.sessions, &token.hash()).await {
            Ok(session) => self.grant(session).await,
            Err(error) => Err(authentication_error(error)),
        };
        granted.inspect_err(mark_fault)
    }

    #[tracing::instrument(skip_all, fields(%session, otel.status_code = tracing::field::Empty))]
    async fn authorize_session(
        &self,
        session: AgentSessionId,
    ) -> Result<SessionGrant, EgressError> {
        let granted = match self.sessions.get(session).await.and_then(open_session) {
            Ok(session) => self.grant(session).await,
            Err(error) => Err(authentication_error(error)),
        };
        granted.inspect_err(mark_fault)
    }
}

fn authentication_error(error: AgentSessionError) -> EgressError {
    match error {
        AgentSessionError::Forbidden => EgressError::Unauthenticated("unknown session token"),
        AgentSessionError::NotFound(_) => EgressError::Unauthenticated("unknown session"),
        AgentSessionError::Disconnected(_) => EgressError::SessionClosed,
        error => EgressError::Internal(rootcause::report!(
            "could not authenticate session: {error}"
        )),
    }
}

impl<Sessions> StoredTokenSessionAuthority<Sessions>
where
    Sessions: AgentSessionRepo,
{
    async fn grant(&self, session: AgentSession) -> Result<SessionGrant, EgressError> {
        // The grant is a person's: everything egress does, it does with the
        // owner's credentials, and a bot or team has none to spend. Refused
        // as an admission the token fails, in our own fixed words like every
        // other gate here, rather than resolved as though the owner were a
        // user.
        let owner = match &session.owner_id {
            Owner::User(owner) => owner.clone(),
            Owner::Bot(_) | Owner::Team(_) => {
                return Err(EgressError::Unauthenticated(
                    "the session is not owned by a user",
                ));
            }
        };

        // A repository is optional for MCP-only sessions. The domain service
        // requires one only for git requests; a malformed stored URL still
        // indicates a configuration error.
        let repo = session
            .repo_url
            .as_deref()
            .map(|url| {
                RepoSlug::parse_github_url(url).ok_or_else(|| {
                    EgressError::Internal(rootcause::report!(
                        "session {} has an invalid github repository URL",
                        session.id
                    ))
                })
            })
            .transpose()?;

        // The agent's own names for the apps it listed, off the row's
        // snapshot, so a refusal can say "Google Sheets" rather than
        // "google_sheets". A slug the strict parse refuses could never have
        // been advertised, so skipping it changes nothing the sandbox can
        // see. The permission is `selection`, read off the same snapshot.
        let mcp_servers = session
            .mcp_servers
            .servers()
            .iter()
            .filter_map(|server| {
                McpServerSlug::parse(&server.app_slug).map(|slug| McpServerListing {
                    slug,
                    name: server.server_name.clone(),
                })
            })
            .collect();
        let selection = agent_selection(&session.mcp_servers);

        // Read beside the row rather than off it: the harness writes it at
        // every dispatch, and a call is judged by who prompted the turn
        // running now.
        let prompter = self
            .sessions
            .turn_prompter(session.id)
            .await
            .map_err(|error| {
                EgressError::Internal(rootcause::report!(
                    "could not read who prompted the turn: {error}"
                ))
            })?;

        Ok(SessionGrant {
            session: session.id,
            owner,
            agent: session.bot_id,
            repo,
            mcp_servers,
            selection,
            prompter,
        })
    }
}
