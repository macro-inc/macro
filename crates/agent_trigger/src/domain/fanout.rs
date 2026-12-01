//! Fan-out guards: which session an agent acted from when its action starts
//! another agent's session.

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
