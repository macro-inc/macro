//! Keeps an agent teammate's Tasks pane live: when a task assigned to the
//! agent is created or changes (or the agent is taken off it), the people
//! viewing one of its 1:1 direct messages are told, as the realtime message
//! `team_agent_tasks_changed`, and read their list again with their own
//! access. The message carries no task content.
//!
//! Pushes are coalesced per agent, at most one every [`PUSH_INTERVAL`] on
//! one replica: a burst of changes (a job editing many tasks) sends one now
//! and one more when the interval ends.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use tokio::time::Instant;
use tracing::{Instrument as _, field::Empty};
use uuid::Uuid;

use super::activity::{DirectMessageViewers, viewed_direct_messages};

#[cfg(test)]
mod test;

/// The shortest time between two pushes for one agent.
pub const PUSH_INTERVAL: Duration = Duration::from_secs(1);

/// A task that was created, changed or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskChange {
    /// The task's document id.
    pub task_id: String,
    /// Users the change itself names beside the task's current assignees:
    /// an Assignees change's assignees before and after it, so an agent
    /// taken off the task hears it too.
    pub named_users: Vec<String>,
}

/// An agent teammate a changed task concerns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskTeammate {
    /// The agent.
    pub agent: MacroUserIdStr<'static>,
    /// Its team.
    pub team_id: Uuid,
}

/// Pushed to the people viewing one of the agent's 1:1 direct messages:
/// realtime message `team_agent_tasks_changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "inbound", schema(as = TeamAgentTasksChangedPush))]
pub struct DmTasksChanged {
    /// The agent (its user id, the team agent's id).
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub team_agent_id: MacroUserIdStr<'static>,
    /// The direct message.
    pub channel_id: Uuid,
}

/// One direct message's viewers, the agent left out, and what they get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmTasksPush {
    /// The direct message's viewers.
    pub users: Vec<MacroUserIdStr<'static>>,
    /// What they get.
    pub message: DmTasksChanged,
}

/// Which agent teammates a task change concerns.
pub trait TaskTeammates: Send + Sync + 'static {
    /// Lookup failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The agent teammates among the task's current assignees and the
    /// change's named users.
    fn teammates(
        &self,
        change: &TaskChange,
    ) -> impl Future<Output = Result<Vec<TaskTeammate>, Self::Err>> + Send;
}

/// The agent's direct message viewers, and how to tell them its tasks
/// changed.
pub trait TasksAudience: DirectMessageViewers {
    /// Tell every direct message's viewers, in one call.
    fn push_tasks_changed(
        &self,
        pushes: Vec<DmTasksPush>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// When an agent's push goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// Now.
    Now,
    /// After this long, when the interval since the last push ends.
    After(Duration),
    /// A push is already waiting and will carry this change.
    Coalesced,
}

/// One agent's pushes.
#[derive(Debug, Clone, Copy)]
struct AgentPushes {
    /// When the next push may go.
    next_at: Instant,
    /// Whether a push is waiting for `next_at`.
    waiting: bool,
}

/// Per agent: when it may be pushed to next, and whether a push waits.
#[derive(Debug, Default)]
pub struct PushThrottle {
    agents: HashMap<MacroUserIdStr<'static>, AgentPushes>,
}

impl PushThrottle {
    /// Decide when the agent's push for a change at `now` goes. A change
    /// while a push waits rides on it; one within [`PUSH_INTERVAL`] of the
    /// last push waits for the interval to end.
    pub fn admit(&mut self, agent: &MacroUserIdStr<'static>, now: Instant) -> Admission {
        // Agents neither waiting nor inside their interval are forgotten.
        self.agents
            .retain(|_, pushes| pushes.waiting || pushes.next_at > now);

        let Some(pushes) = self.agents.get_mut(agent) else {
            self.agents.insert(
                agent.clone(),
                AgentPushes {
                    next_at: now + PUSH_INTERVAL,
                    waiting: false,
                },
            );
            return Admission::Now;
        };

        if pushes.waiting {
            return Admission::Coalesced;
        }

        pushes.waiting = true;
        Admission::After(pushes.next_at - now)
    }

    /// The agent's waiting push goes at `now`.
    pub fn sent(&mut self, agent: &MacroUserIdStr<'static>, now: Instant) {
        self.agents.insert(
            agent.clone(),
            AgentPushes {
                next_at: now + PUSH_INTERVAL,
                waiting: false,
            },
        );
    }
}

/// What one change did, for its caller's span: counts only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TasksChanged {
    /// Agent teammates the change concerns.
    pub teammates: usize,
    /// Agents pushed to now.
    pub pushed_now: usize,
    /// Agents whose push waits for the interval to end.
    pub delayed: usize,
    /// Agents whose waiting push carries the change.
    pub coalesced: usize,
}

/// Why a change couldn't be handled.
#[derive(Debug, thiserror::Error)]
pub enum TasksChangedError {
    /// The teammates couldn't be read.
    #[error("could not read a task's agent teammates: {0:?}")]
    Teammates(rootcause::Report),
}

/// Tells agents' direct message viewers that their tasks changed.
pub struct TasksChangedPushes<Teammates, Audience> {
    teammates: Teammates,
    audience: Arc<Audience>,
    throttle: Arc<Mutex<PushThrottle>>,
}

impl<Teammates: TaskTeammates, Audience: TasksAudience> TasksChangedPushes<Teammates, Audience> {
    /// Build on the teammate lookup and the audience.
    pub fn new(teammates: Teammates, audience: Audience) -> Self {
        Self {
            teammates,
            audience: Arc::new(audience),
            throttle: Arc::default(),
        }
    }

    /// Push, now or once the agent's interval ends, to the viewers of the
    /// direct messages of every agent teammate the change concerns. A failed
    /// push is logged: the pane reads its list again on its next load.
    pub async fn changed(&self, change: &TaskChange) -> Result<TasksChanged, TasksChangedError> {
        let teammates = self.teammates.teammates(change).await.map_err(|error| {
            TasksChangedError::Teammates(rootcause::Report::new(error).into_dynamic())
        })?;

        let mut changed = TasksChanged {
            teammates: teammates.len(),
            ..TasksChanged::default()
        };
        for teammate in teammates {
            let admission = match self.throttle.lock() {
                Ok(mut throttle) => throttle.admit(&teammate.agent, Instant::now()),
                Err(_) => Admission::Now,
            };

            match admission {
                Admission::Now => {
                    push(self.audience.as_ref(), &teammate).await;
                    changed.pushed_now += 1;
                }
                Admission::After(delay) => {
                    self.push_after(teammate, delay);
                    changed.delayed += 1;
                }
                Admission::Coalesced => changed.coalesced += 1,
            }
        }
        Ok(changed)
    }

    /// Push once `delay` has passed, beside the caller, under its span.
    fn push_after(&self, teammate: TaskTeammate, delay: Duration) {
        let audience = Arc::clone(&self.audience);
        let throttle = Arc::clone(&self.throttle);
        tokio::spawn(
            async move {
                tokio::time::sleep(delay).await;
                if let Ok(mut throttle) = throttle.lock() {
                    throttle.sent(&teammate.agent, Instant::now());
                }
                push(audience.as_ref(), &teammate).await;
            }
            .in_current_span(),
        );
    }
}

/// Tell the viewers of the agent's 1:1 direct messages that its tasks
/// changed, in one batch.
async fn push<Audience: TasksAudience>(audience: &Audience, teammate: &TaskTeammate) {
    // Ids and counts only: the agent's user id carries an email.
    let span = tracing::info_span!(
        "team_agent.tasks_changed.push",
        agent.telemetry_id = %agent_credentials::telemetry_id(teammate.agent.as_ref()),
        agent.team.id = %teammate.team_id,
        tasks_changed.dm_channels = Empty,
        tasks_changed.failed_lookups = Empty,
        tasks_changed.pushed = Empty,
        tasks_changed.outcome = Empty,
    );
    async {
        let span = tracing::Span::current();
        let channels = match audience.direct_messages(&teammate.agent).await {
            Ok(channels) => channels,
            Err(error) => {
                span.record("tasks_changed.outcome", "dm_lookup_failed");
                tracing::warn!(error = ?error, "could not read an agent's direct messages");
                return;
            }
        };
        span.record("tasks_changed.dm_channels", channels.len());

        let viewed = viewed_direct_messages(audience, &channels, &teammate.agent).await;
        let mut failed_lookups = 0_usize;
        let mut pushes = Vec::new();
        for (channel, viewers) in viewed {
            let Some(viewers) = viewers else {
                failed_lookups += 1;
                continue;
            };
            if viewers.is_empty() {
                continue;
            }
            pushes.push(DmTasksPush {
                users: viewers,
                message: DmTasksChanged {
                    team_agent_id: teammate.agent.clone(),
                    channel_id: channel,
                },
            });
        }
        span.record("tasks_changed.failed_lookups", failed_lookups);

        if pushes.is_empty() {
            span.record("tasks_changed.outcome", "unwatched");
            return;
        }

        let count = pushes.len();
        match audience.push_tasks_changed(pushes).await {
            Ok(()) => {
                span.record("tasks_changed.pushed", count);
                span.record("tasks_changed.outcome", "pushed");
            }
            Err(error) => {
                span.record("tasks_changed.outcome", "push_failed");
                tracing::warn!(error = ?error, "could not push an agent's changed tasks");
            }
        }
    }
    .instrument(span)
    .await;
}
