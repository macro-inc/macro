//! The connector token: what Macro presents to the connector service to act
//! for one user. Every request to the service carries a fresh one, so this
//! port is the one place a call to a user's app is authorized.

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// Who a connector token acts for: the user, and the agent, agent session
/// and routine the call is part of, if any (recorded in the service's
/// audit). Two subjects that differ in any field get different tokens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TokenSubject {
    /// The Macro user whose connections the bearer uses.
    pub user: MacroUserIdStr<'static>,
    /// The agent acting for the user.
    pub agent_id: Option<Uuid>,
    /// The agent session the call is part of.
    pub agent_session_id: Option<Uuid>,
    /// The routine the call is part of.
    pub routine_id: Option<Uuid>,
}

impl TokenSubject {
    /// The user alone, with no agent, session or routine.
    pub fn user(user: MacroUserIdStr<'static>) -> Self {
        Self::acting(user, CallContext::default())
    }

    /// The user, acting through the agent, session and routine `context`
    /// names.
    pub fn acting(user: MacroUserIdStr<'static>, context: CallContext) -> Self {
        Self {
            user,
            agent_id: context.agent_id,
            agent_session_id: context.agent_session_id,
            routine_id: context.routine_id,
        }
    }
}

/// The agent, agent session and routine a call to a user's connection is
/// part of, as far as the caller knows them: the egress proxy knows the
/// session's agent and session, a routine its routine. A source that mints
/// per call (the connector service) puts them in the token; the others
/// ignore them. The default is the user alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CallContext {
    /// The agent acting for the user.
    pub agent_id: Option<Uuid>,
    /// The agent session the call is part of.
    pub agent_session_id: Option<Uuid>,
    /// The routine the call is part of.
    pub routine_id: Option<Uuid>,
}

/// A minted connector token. `Debug` never prints it; read it only to put
/// it in an `Authorization` header.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectorToken(String);

impl ConnectorToken {
    /// Wrap a compact JWS.
    pub fn new(token: String) -> Self {
        Self(token)
    }

    /// The token, for the `Authorization: Bearer` header only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ConnectorToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConnectorToken(***)")
    }
}

/// Mints connector tokens.
///
/// `#[async_trait]` because the connector service's source holds it as
/// `Arc<dyn ConnectorTokens>`, whichever key signs.
#[async_trait::async_trait]
pub trait ConnectorTokens: Send + Sync {
    /// A token for `subject` with time left to use it.
    async fn token(&self, subject: &TokenSubject) -> Result<ConnectorToken, rootcause::Report>;
}
