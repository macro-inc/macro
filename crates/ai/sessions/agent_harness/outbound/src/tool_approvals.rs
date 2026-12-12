//! Telling people about tool calls the egress proxy holds for the owner.
//!
//! Each state of a held call becomes a frame in the session's log, which is
//! what the session view renders and answers from; a call that starts
//! waiting also notifies the owner, the only person who can approve it, and
//! every change reaches the harness, which tells the thread that prompted
//! the turn. All best-effort: the hold stands on its approval row either way.
//!
//! A subagent run's hold stays in the run (its turn waits on it, and the
//! answer names it), but the owner is told under the run's conversation
//! ([`AgentSession::conversation_id`]): the notification opens the parent,
//! and the parent's list row re-reads as waiting while the run is held.
//!
//! Also here: releasing a session's held calls when its turn ends, stops, or
//! the session is deleted, by listening to the same lifecycle facts the
//! harness publishes.

use std::pin::Pin;
use std::sync::Arc;

use agent_egress_core::ports::ToolApprovalAnnouncer;
use agent_session_core::events::AgentSessionLifecycleEvent;
use agent_session_core::lifecycle::session_identity;
use agent_session_core::model::AgentSession;
use agent_session_core::ports::AgentSessionLifecyclePublisher;
use agent_session_core::service::AgentSessionService;
use agent_session_core::session_list_realtime::SessionListSignal;
use macro_user_id::user_id::MacroUserIdStr;
use {agent_egress_core::approval::ToolApproval, agent_egress_core::approval::ToolApprovalAnswers};

use agent_harness_core::model::{HeldToolCall, ToolApprovalChange};
use agent_harness_core::notifications::plan_tool_approval;
use agent_harness_core::ports::{AgentSessionNotifier, HeldToolCallObserver};

#[cfg(test)]
mod test;

/// [`ToolApprovalAnnouncer`] over the session's log, the notifier, the
/// harness, and the session list.
pub struct SessionToolApprovalAnnouncer<Sessions, Notifier, HeldCalls, Lists> {
    sessions: Sessions,
    notifier: Notifier,
    held_calls: HeldCalls,
    lists: Lists,
}

impl<Sessions, Notifier, HeldCalls, Lists>
    SessionToolApprovalAnnouncer<Sessions, Notifier, HeldCalls, Lists>
{
    /// Announce through `sessions`' log, `notifier`, `held_calls`, and
    /// `lists`, which re-reads a subagent run's conversation in its viewers'
    /// lists.
    pub fn new(
        sessions: Sessions,
        notifier: Notifier,
        held_calls: HeldCalls,
        lists: Lists,
    ) -> Self {
        Self {
            sessions,
            notifier,
            held_calls,
            lists,
        }
    }
}

impl<Sessions, Notifier, HeldCalls, Lists>
    SessionToolApprovalAnnouncer<Sessions, Notifier, HeldCalls, Lists>
where
    Sessions: AgentSessionService,
    Notifier: AgentSessionNotifier,
    Lists: SessionListSignal,
{
    async fn record(&self, approval: &ToolApproval) {
        if let Err(error) = self
            .sessions
            .record_frame(approval.session, approval.notice().to_server_message())
            .await
        {
            tracing::error!(
                error = ?error,
                session = %approval.session,
                approval = %approval.id,
                "could not record a held tool call in the session log"
            );
        }
    }

    /// The held call's session, or `None` (logged) when it can't be read:
    /// the hold stands without it.
    async fn session(&self, approval: &ToolApproval) -> Option<AgentSession> {
        self.sessions
            .get_session(approval.session)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    error = ?error,
                    session = %approval.session,
                    approval = %approval.id,
                    "could not read the session of a held tool call"
                );
            })
            .ok()
    }

    /// Tell the owner, under the conversation they answer in.
    async fn notify_owner(
        &self,
        approval: &ToolApproval,
        session: &AgentSession,
    ) -> anyhow::Result<()> {
        let conversation = if session.is_subagent() {
            self.sessions.get_session(session.conversation_id()).await?
        } else {
            session.clone()
        };
        let (bot, participants) = tokio::try_join!(
            self.sessions.session_bot(conversation.bot_id),
            self.sessions.session_participants(conversation.id),
        )?;
        let identity = session_identity(&conversation, &bot, participants)?;
        self.notifier
            .notify(plan_tool_approval(
                &identity,
                approval.id.as_uuid(),
                approval.requested_by.as_ref(),
                &approval.server_slug,
                &approval.server_name,
                &approval.tool_name,
            ))
            .await;
        Ok(())
    }

    /// A run's hold changed whether its conversation waits on the owner:
    /// have the conversation's list row read again. A top-level session's
    /// own row already moved with the frame its log recorded.
    async fn signal_conversation(&self, session: &AgentSession) {
        if !session.is_subagent() {
            return;
        }
        let conversation = session.conversation_id();
        if let Err(error) = self.lists.session_changed(conversation).await {
            tracing::warn!(
                error = ?error,
                session = %session.id,
                %conversation,
                "could not signal a subagent run's conversation"
            );
        }
    }
}

impl<Sessions, Notifier, HeldCalls, Lists> ToolApprovalAnnouncer
    for SessionToolApprovalAnnouncer<Sessions, Notifier, HeldCalls, Lists>
where
    Sessions: AgentSessionService,
    Notifier: AgentSessionNotifier,
    HeldCalls: HeldToolCallObserver,
    Lists: SessionListSignal,
{
    async fn requested(&self, approval: &ToolApproval, _owner: &MacroUserIdStr<'static>) {
        self.record(approval).await;
        self.held_calls.changed(
            approval.session,
            ToolApprovalChange::Held(HeldToolCall {
                approval_id: approval.id.to_string(),
                server_slug: approval.server_slug.clone(),
                server_name: approval.server_name.clone(),
                tool_name: approval.tool_name.clone(),
            }),
        );
        let Some(session) = self.session(approval).await else {
            return;
        };
        self.signal_conversation(&session).await;
        if let Err(error) = self.notify_owner(approval, &session).await {
            tracing::warn!(
                error = ?error,
                session = %approval.session,
                approval = %approval.id,
                "could not notify the owner of a held tool call"
            );
        }
    }

    async fn resolved(&self, approval: &ToolApproval) {
        self.record(approval).await;
        self.held_calls.changed(
            approval.session,
            ToolApprovalChange::Settled {
                approval_id: approval.id.to_string(),
            },
        );
        if let Some(session) = self.session(approval).await {
            self.signal_conversation(&session).await;
        }
    }
}

/// Publishes lifecycle facts through `inner`, releasing a session's held
/// tool calls first when its turn ends, it stops, or it is deleted: none of
/// those leaves anybody waiting on the answer.
pub struct ReleaseHeldCallsOnTurnEnd<Inner, Approvals> {
    inner: Inner,
    approvals: Arc<Approvals>,
}

impl<Inner, Approvals> ReleaseHeldCallsOnTurnEnd<Inner, Approvals> {
    /// Wrap `inner`, releasing through `approvals`.
    pub fn new(inner: Inner, approvals: Arc<Approvals>) -> Self {
        Self { inner, approvals }
    }
}

impl<Inner, Approvals> AgentSessionLifecyclePublisher
    for ReleaseHeldCallsOnTurnEnd<Inner, Approvals>
where
    Inner: AgentSessionLifecyclePublisher,
    Approvals: ToolApprovalAnswers,
{
    fn publish(
        &self,
        event: AgentSessionLifecycleEvent,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            let ended = match &event {
                AgentSessionLifecycleEvent::TurnEnded(ended) => Some(ended.identity.session_id),
                AgentSessionLifecycleEvent::Stopped(stopped) => Some(stopped.identity.session_id),
                AgentSessionLifecycleEvent::Deleted(deleted) => Some(deleted.identity.session_id),
                _ => None,
            };
            if let Some(session) = ended
                && let Err(error) = self.approvals.release_session(session).await
            {
                tracing::warn!(
                    error = ?error,
                    %session,
                    "could not release a session's held tool calls"
                );
            }
            self.inner.publish(event).await;
        })
    }
}
