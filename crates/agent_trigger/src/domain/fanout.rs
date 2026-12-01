//! Fan-out guards: which session an agent acted from when its action starts
//! another agent's session, and how deep a chain of such sessions may go.

use std::num::NonZeroU8;

use agent_session::domain::error::Result as AgentResult;
use agent_session::domain::lineage::{ActingSession, SessionLineageRepo};
use macro_uuid::Uuid;
use trigger_context::TriggerOrigin;
use trigger_context::origin::Root;

#[cfg(test)]
mod test;

/// An origin with its acting agent's session named, when it could be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attributed {
    /// What opens the session.
    pub origin: TriggerOrigin,
    /// The session the acting agent ran in, when an agent acted and its
    /// invocation names a session that still exists.
    pub acting: Option<ActingSession>,
}

/// Name the session an acting agent ran in. `correlation` is the agent
/// invocation the source event carried. A person's action, or an agent's
/// that names no recorded session, keeps its origin as it is: an agent's
/// stays unattributed.
#[tracing::instrument(
    name = "agent.fanout.lineage",
    err,
    skip_all,
    fields(
        agent.fanout.agent = tracing::field::Empty,
        agent.fanout.unattributed = tracing::field::Empty,
        agent.session.parent_id = tracing::field::Empty,
        agent.fanout.root = tracing::field::Empty,
        agent.fanout.depth = tracing::field::Empty,
    )
)]
pub async fn attribute(
    mut origin: TriggerOrigin,
    correlation: Option<Uuid>,
    lineage: &impl SessionLineageRepo,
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
        Some(correlation) => lineage.acting_session(correlation).await?,
        None => None,
    };
    span.record("agent.fanout.unattributed", acting.is_none());
    if let Some(acting) = &acting {
        agent.lineage = acting.lineage();
        span.record(
            "agent.session.parent_id",
            tracing::field::display(acting.session),
        );
        span.record(
            "agent.fanout.root",
            match acting.root {
                Root::Person { .. } => "person",
                Root::Routine { .. } => "routine",
            },
        );
        span.record("agent.fanout.depth", acting.child_depth());
    }
    Ok(Attributed { origin, acting })
}

/// How many agent sessions a chain may hold, counting from the person or
/// routine whose work it is: a session an agent opens past this does not
/// start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxFanoutDepth(NonZeroU8);

/// The depth every host holds agent chains to: a person's request, the
/// sessions its agent starts, and the sessions those start. The same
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

/// Whether a session an agent's action would open may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// It may: start it with this origin.
    Start(Box<Attributed>),
    /// It would be deeper in an agent chain than the limit allows.
    TooDeep {
        /// How deep it would have been.
        depth: u8,
        /// The deepest allowed.
        max_depth: u8,
    },
}

/// Attributes sessions agents open and refuses those too deep in a chain.
#[derive(Debug, Clone)]
pub struct FanoutGuard<Lineage> {
    lineage: Lineage,
    max_depth: MaxFanoutDepth,
}

impl<Lineage: SessionLineageRepo> FanoutGuard<Lineage> {
    /// Guard with the session lineage store and the configured limit.
    pub fn new(lineage: Lineage, max_depth: MaxFanoutDepth) -> Self {
        Self { lineage, max_depth }
    }

    /// Attribute the origin, then refuse it when the session it opens would
    /// be deeper than the limit. A person's or a routine's action is depth 0
    /// and always starts. An agent whose session was not recorded is counted
    /// one step from a person, the least it can be, so a gap in attribution
    /// never refuses work by itself.
    #[tracing::instrument(
        name = "agent.fanout.admit_depth",
        err,
        skip_all,
        fields(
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
        let attributed = attribute(origin, correlation, &self.lineage).await?;
        let depth = match (&attributed.acting, attributed.origin.acting_agent()) {
            (Some(acting), _) => acting.child_depth(),
            (None, Some(_)) => 1,
            (None, None) => 0,
        };
        let span = tracing::Span::current();
        span.record("agent.fanout.depth", depth);
        if depth > self.max_depth.get() {
            span.record("agent.fanout.outcome", "refused_depth");
            tracing::info!(
                depth,
                max_depth = self.max_depth.get(),
                "refused a session too deep in an agent chain"
            );
            return Ok(Admission::TooDeep {
                depth,
                max_depth: self.max_depth.get(),
            });
        }
        span.record("agent.fanout.outcome", "start");
        Ok(Admission::Start(Box::new(attributed)))
    }
}
