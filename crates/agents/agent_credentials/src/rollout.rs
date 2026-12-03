//! The agent teammates rollout for an agent account.
//!
//! PostHog targets people (for example by email domain), and an agent's own
//! `@agents.macro.invalid` account never matches. So an agent's rollout is
//! its team's rollout as seen by the person who invited it: every surface an
//! agent itself calls (its enrollment, git, model and speech gateways, MCP
//! keys) evaluates [`AGENT_TEAMMATES_FLAG`] for the agent's creator
//! (`team_agents.created_by`), through [`agent_teammates_enabled`]. When the
//! creator's account was deleted (`created_by` is cleared), the team's owner
//! decides instead.
//!
//! Fails closed: no flag provider, no `team_agents` row, no one to follow,
//! or a failed lookup or load all mean off. A creator who later leaves the
//! team still decides: the flag is a rollout gate, not authorization, and a
//! team stops an agent by removing it.

use std::collections::HashMap;
use std::future::Future;

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

use crate::AGENT_TEAMMATES_FLAG;

#[cfg(feature = "postgres")]
mod postgres;
#[cfg(test)]
mod test;

#[cfg(feature = "postgres")]
pub use postgres::{AgentSeat, PgAgentCreators};

/// Who invited each agent teammate.
pub trait AgentCreators: Send + Sync {
    /// The person whose rollout `agent` follows: who invited it, or its
    /// team's owner when that account is gone. `None` when the account is no
    /// agent teammate, or there is no one to follow.
    fn creator_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<MacroUserIdStr<'static>>, Report>> + Send;
}

/// Whether agent teammates are on for `agent`: the flag as its creator sees
/// it. See the [module docs](self).
///
/// Its span records the agent (as a telemetry id) and the outcome:
/// `agent_teammates.enabled`, or `agent_teammates.off_reason` when it fails
/// closed (`no_flags`, `no_creator`, `creator_lookup_failed`,
/// `flags_failed`).
#[tracing::instrument(
    name = "agent_teammates.rollout",
    skip_all,
    fields(
        agent = %crate::telemetry_id(agent.as_ref()),
        agent_teammates.enabled = tracing::field::Empty,
        agent_teammates.off_reason = tracing::field::Empty,
    )
)]
pub async fn agent_teammates_enabled<Creators: AgentCreators, Flags: FeatureFlags>(
    creators: &Creators,
    flags: Option<&Flags>,
    agent: &MacroUserIdStr<'_>,
) -> bool {
    let span = tracing::Span::current();
    let off = |reason: &str| {
        span.record("agent_teammates.enabled", false);
        span.record("agent_teammates.off_reason", reason);
        false
    };

    let Some(flags) = flags else {
        return off("no_flags");
    };

    let agent_id = crate::telemetry_id(agent.as_ref());

    let creator = match creators.creator_of(agent).await {
        Ok(Some(creator)) => creator,
        Ok(None) => {
            tracing::warn!(
                agent = %agent_id,
                "this agent has no creator or team owner; agent teammates are off for it"
            );
            return off("no_creator");
        }
        Err(error) => {
            tracing::warn!(
                agent = %agent_id,
                ?error,
                "could not read this agent's creator; agent teammates are off for it"
            );
            return off("creator_lookup_failed");
        }
    };

    match flags.load(&creator).await {
        Ok(snapshot) => {
            let enabled = snapshot.is_enabled(AGENT_TEAMMATES_FLAG);
            span.record("agent_teammates.enabled", enabled);
            enabled
        }
        Err(error) => {
            tracing::warn!(
                agent = %agent_id,
                ?error,
                "could not load the feature flags of this agent's creator; agent teammates are off for it"
            );
            off("flags_failed")
        }
    }
}

/// An in-memory [`AgentCreators`] for tests. Agents without a creator set
/// have none.
#[derive(Clone, Default)]
pub struct FakeAgentCreators {
    creators: HashMap<MacroUserIdStr<'static>, MacroUserIdStr<'static>>,
}

impl FakeAgentCreators {
    /// Record that `creator` invited `agent`.
    pub fn set(&mut self, agent: MacroUserIdStr<'static>, creator: MacroUserIdStr<'static>) {
        self.creators.insert(agent, creator);
    }
}

impl AgentCreators for FakeAgentCreators {
    async fn creator_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, Report> {
        Ok(self.creators.get(agent).cloned())
    }
}
