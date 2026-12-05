//! Carries every agent session's list-field changes to its viewers, so their session lists stay
//! live.

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

use super::model::{
    AgentSessionActivitySummarized, AgentSessionId, AgentSessionRenamed, LogAppended,
};
use super::ports::{AgentSessionQueueChanged, AgentSessionRealtime};

/// Tells viewers of a session that its list fields changed.
pub trait SessionListSignal: Clone + Send + Sync + 'static {
    /// Best effort: a viewer that misses a signal catches up when it next refetches.
    fn session_changed(
        &self,
        session: AgentSessionId,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send;
}

/// [`AgentSessionRealtime`] that also tells a session's viewers when its list fields change
/// (turn state, name, archive, pull request, branch, task), as a Soup patch on the session: their
/// Soup lists re-read the row. Log frames change no list field and only pass
/// through. A session's creation and deletion reach lists from its lifecycle events instead.
///
/// The signal runs off the caller's task on tasks tracked by `tasks`: session log writes publish
/// through here, and must not wait for it.
#[derive(Clone)]
pub struct SessionListRealtime<Inner, S> {
    inner: Inner,
    signal: S,
    tasks: TaskTracker,
}

impl<Inner, S> SessionListRealtime<Inner, S> {
    /// Publish through `inner`, then signal through `signal`.
    pub fn new(inner: Inner, signal: S, tasks: TaskTracker) -> Self {
        Self {
            inner,
            signal,
            tasks,
        }
    }
}

impl<Inner, S: SessionListSignal> SessionListRealtime<Inner, S> {
    fn signal_changed(&self, session: AgentSessionId) {
        let signal = self.signal.clone();
        let span = tracing::info_span!(
            "agent_session.soup_patch",
            agent.session.id = %session,
            outcome = tracing::field::Empty,
        );
        self.tasks.spawn(
            async move {
                let outcome = match signal.session_changed(session).await {
                    Ok(()) => "signalled",
                    Err(error) => {
                        tracing::warn!(error = ?error, "failed to signal an agent session change");
                        "failed"
                    }
                };
                tracing::Span::current().record("outcome", outcome);
            }
            .instrument(span),
        );
    }
}

impl<Inner, S> AgentSessionRealtime for SessionListRealtime<Inner, S>
where
    Inner: AgentSessionRealtime + Sync,
    S: SessionListSignal,
{
    fn publish(
        &self,
        event: LogAppended,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send {
        self.inner.publish(event)
    }

    async fn publish_updated(&self, session: AgentSessionId) -> std::result::Result<(), Report> {
        let published = self.inner.publish_updated(session).await;
        self.signal_changed(session);
        published
    }

    async fn publish_turn_updated(
        &self,
        session: AgentSessionId,
    ) -> std::result::Result<(), Report> {
        let published = self.inner.publish_turn_updated(session).await;
        self.signal_changed(session);
        published
    }

    async fn publish_renamed(&self, event: AgentSessionRenamed) -> std::result::Result<(), Report> {
        let session = event.agent_session_id;
        let published = self.inner.publish_renamed(event).await;
        self.signal_changed(session);
        published
    }

    fn viewers_before_delete(
        &self,
        session: AgentSessionId,
    ) -> impl Future<Output = std::result::Result<Vec<MacroUserIdStr<'static>>, Report>> + Send
    {
        self.inner.viewers_before_delete(session)
    }

    fn publish_deleted(
        &self,
        session: AgentSessionId,
        viewers: Vec<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send {
        self.inner.publish_deleted(session, viewers)
    }

    fn publish_activity_summarized(
        &self,
        event: AgentSessionActivitySummarized,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send {
        self.inner.publish_activity_summarized(event)
    }

    fn publish_queue_changed(
        &self,
        event: AgentSessionQueueChanged,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send {
        self.inner.publish_queue_changed(event)
    }

    fn publish_changes_updated(
        &self,
        session: AgentSessionId,
    ) -> impl Future<Output = std::result::Result<(), Report>> + Send {
        self.inner.publish_changes_updated(session)
    }
}
