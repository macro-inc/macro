//! Fan-out guards for agent teammates: which session an agent acted from
//! when its action starts another agent's session, and how deep a chain a
//! teammate is the root of may go. Chains with a person or a routine at the
//! root are attributed but never refused.

use std::num::NonZeroU8;
use std::sync::Arc;

use agent_correlation::domain::CorrelationRepository;
use agent_session::domain::error::Result as AgentResult;
use agent_session::domain::lineage::{ActingSession, SessionLineageRepo};
use macro_uuid::Uuid;
use trigger_context::TriggerOrigin;
use trigger_context::origin::Root;

#[cfg(test)]
pub(crate) mod test;

/// An origin with its acting agent's session named, when it could be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attributed {
    /// What opens the session.
    pub origin: TriggerOrigin,
    /// The session the acting agent ran in, when an agent acted and its
    /// invocation names a session that still exists.
    pub acting: Option<ActingSession>,
}

/// How many agent sessions a teammate's chain may hold, the teammate's own
/// action counted as the first: a session past this does not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxFanoutDepth(NonZeroU8);

/// The depth every host holds teammates' chains to: the session a
/// teammate's action starts, and the sessions that one starts. The same
/// everywhere; a per-team limit would be data, not configuration.
pub const MAX_FANOUT_DEPTH: MaxFanoutDepth = MaxFanoutDepth::new(NonZeroU8::new(2).unwrap());

impl MaxFanoutDepth {
    /// A limit of `depth` agent sessions.
    #[must_use]
    pub const fn new(depth: NonZeroU8) -> Self {
        Self(depth)
    }

    /// The deepest session allowed.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0.get()
    }
}

/// Whether a session an action would open may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// It may: start it with this origin.
    Start(Box<Attributed>),
    /// It would be deeper in a teammate's chain than the limit allows.
    TooDeep {
        /// How deep it would have been.
        depth: u8,
        /// The deepest allowed.
        max_depth: u8,
    },
}

/// What the guard found about a session's chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chain {
    /// A person or a routine is its root: not held.
    NotTeammate,
    /// A teammate is its root; the session would be this deep.
    Teammate { depth: u8 },
}

/// Attributes the sessions actions open, and refuses those too deep in a
/// chain a teammate started.
#[derive(Clone)]
pub struct FanoutGuard<Lineage> {
    correlations: Arc<dyn CorrelationRepository>,
    lineage: Lineage,
    max_depth: MaxFanoutDepth,
}

impl<Lineage: SessionLineageRepo> FanoutGuard<Lineage> {
    /// Guard with the invocation store, the session lineage store and the
    /// limit.
    pub fn new(
        correlations: Arc<dyn CorrelationRepository>,
        lineage: Lineage,
        max_depth: MaxFanoutDepth,
    ) -> Self {
        Self {
            correlations,
            lineage,
            max_depth,
        }
    }

    /// The session an agent invocation ran in, with its chain.
    async fn acting_session(&self, correlation: Uuid) -> AgentResult<Option<ActingSession>> {
        let Some(found) = self
            .correlations
            .find(correlation)
            .await
            .map_err(anyhow::Error::from)?
        else {
            return Ok(None);
        };
        self.lineage.acting_session(found.session_id).await
    }

    /// Name the session an acting agent ran in. `correlation` is the agent
    /// invocation the source event carried. A person's action, or an
    /// agent's that names no recorded session, keeps its origin as it is: an
    /// agent's stays unattributed.
    #[tracing::instrument(
        name = "agent.fanout.lineage",
        err,
        skip_all,
        fields(
            agent.fanout.agent = tracing::field::Empty,
            agent.fanout.unattributed = tracing::field::Empty,
            agent.session.parent_id = tracing::field::Empty,
        )
    )]
    pub async fn attribute(
        &self,
        mut origin: TriggerOrigin,
        correlation: Option<Uuid>,
    ) -> AgentResult<Attributed> {
        let span = tracing::Span::current();
        let Some(agent) = origin.acting_agent_mut() else {
            span.record("agent.fanout.agent", false);
            return Ok(Attributed {
                origin,
                acting: None,
            });
        };
        span.record("agent.fanout.agent", true);
        let acting = match correlation {
            Some(correlation) => self.acting_session(correlation).await?,
            None => None,
        };
        span.record("agent.fanout.unattributed", acting.is_none());
        if let Some(acting) = &acting {
            agent.lineage = acting.lineage();
            span.record(
                "agent.session.parent_id",
                tracing::field::display(acting.session),
            );
        }
        Ok(Attributed { origin, acting })
    }

    /// Whose chain the attributed session is in, and how deep in it. A
    /// teammate is an agent, so its own action opens a depth-1 session; an
    /// agent acting for a teammate from a session nobody recorded is at
    /// least one step further.
    async fn chain(&self, attributed: &Attributed) -> AgentResult<Chain> {
        let Some(Root::Person { user }) = attributed.origin.chain_root() else {
            return Ok(Chain::NotTeammate);
        };
        if !self.lineage.is_teammate(&user).await? {
            return Ok(Chain::NotTeammate);
        }
        let depth = match (&attributed.acting, attributed.origin.acting_agent()) {
            (Some(acting), _) => acting.child_depth(),
            (None, Some(_)) => 2,
            (None, None) => 1,
        };
        Ok(Chain::Teammate { depth })
    }

    /// Attribute the origin, then refuse it when a teammate is its chain's
    /// root and the session it opens would be deeper than the limit. Only a
    /// teammate's chain keeps the lineage found; any other origin starts as
    /// the event gave it.
    #[tracing::instrument(
        name = "agent.fanout.admit_depth",
        err,
        skip_all,
        fields(
            agent.fanout.teammate = tracing::field::Empty,
            agent.fanout.depth = tracing::field::Empty,
            agent.fanout.max_depth = self.max_depth.get(),
            agent.fanout.outcome = tracing::field::Empty,
        )
    )]
    pub async fn admit(
        &self,
        origin: TriggerOrigin,
        correlation: Option<Uuid>,
    ) -> AgentResult<Admission> {
        let attributed = self.attribute(origin.clone(), correlation).await?;
        let span = tracing::Span::current();
        let depth = match self.chain(&attributed).await? {
            // Other chains start as they always have: their origin is kept
            // as the event gave it, without the lineage found here.
            Chain::NotTeammate => {
                span.record("agent.fanout.teammate", false);
                span.record("agent.fanout.outcome", "not_held");
                return Ok(Admission::Start(Box::new(Attributed {
                    origin,
                    acting: None,
                })));
            }
            Chain::Teammate { depth } => depth,
        };
        span.record("agent.fanout.teammate", true);
        span.record("agent.fanout.depth", depth);
        if depth > self.max_depth.get() {
            span.record("agent.fanout.outcome", "refused_depth");
            tracing::info!(
                depth,
                max_depth = self.max_depth.get(),
                "refused a session too deep in a teammate's chain"
            );
            return Ok(Admission::TooDeep {
                depth,
                max_depth: self.max_depth.get(),
            });
        }
        span.record("agent.fanout.outcome", "start");
        Ok(Admission::Start(Box::new(attributed)))
    }

    /// The invocation a task's move into a project should carry on to the
    /// assignments it inherits: `correlation` when it names a session in a
    /// teammate's chain, so the sessions those start are counted in it.
    /// Other agents' moves keep inheriting as a plain write.
    #[tracing::instrument(
        name = "agent.fanout.project_hop",
        err,
        skip_all,
        fields(agent.fanout.teammate = tracing::field::Empty)
    )]
    pub async fn teammate_invocation(
        &self,
        correlation: Option<Uuid>,
    ) -> AgentResult<Option<Uuid>> {
        let Some(correlation) = correlation else {
            return Ok(None);
        };
        let teammate = match self.acting_session(correlation).await? {
            Some(ActingSession {
                root: Root::Person { user },
                ..
            }) => self.lineage.is_teammate(&user).await?,
            Some(ActingSession {
                root: Root::Routine { .. },
                ..
            })
            | None => false,
        };
        tracing::Span::current().record("agent.fanout.teammate", teammate);
        Ok(teammate.then_some(correlation))
    }
}
