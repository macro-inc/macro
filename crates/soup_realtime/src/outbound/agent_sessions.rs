//! Resolve PR dependencies through the agent-session domain's existing link port, and carry
//! work registration changes to a session's viewers.
#[cfg(test)]
mod test;

use std::{sync::Arc, time::Duration};

use crate::domain::models::{Patch, SoupRealtimePatch};
use crate::domain::ports::{PullRequestSessions, SoupRealtimeService, UserAccessExpander};
use agent_session::domain::model::AgentSessionId;
use agent_session::domain::ports::SessionViewers;
use agent_session::domain::pull_request_links::SessionPullRequestLinkRepo;
use agent_session::domain::work_registration::{SessionListSignal, WorkRegistrationSignal};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::{Entity, EntityType};
use rootcause::prelude::{Report, ResultExt as _};
use tokio_retry::Retry;

/// Uses the owning session repository to look up links without duplicating its SQL.
pub struct AgentSessionPullRequestLookup<R>(pub R);
impl<R: SessionPullRequestLinkRepo> PullRequestSessions for AgentSessionPullRequestLookup<R> {
    async fn linked_sessions(&self, github_key: &str) -> Result<Vec<Entity<'static>>, Report> {
        Ok(self
            .0
            .sessions_for_pull_request(github_key)
            .await
            .context("finding sessions linked to PR")?
            .into_iter()
            .map(|id| EntityType::AgentSession.with_entity_string(id.to_string()))
            .collect())
    }
}

/// Tells a session's viewers it changed, as a Soup patch on the session.
pub struct SoupWorkRegistrationSignal<S, A> {
    service: Arc<S>,
    access: Arc<A>,
}

impl<S, A> SoupWorkRegistrationSignal<S, A> {
    /// Use the same audience for session list updates and deletion.
    pub fn new(service: Arc<S>, access: Arc<A>) -> Self {
        Self { service, access }
    }
}

impl<S, A> Clone for SoupWorkRegistrationSignal<S, A> {
    fn clone(&self) -> Self {
        Self::new(Arc::clone(&self.service), Arc::clone(&self.access))
    }
}

impl<S: SoupRealtimeService, A> SoupWorkRegistrationSignal<S, A> {
    async fn notify_session(&self, patch: SoupRealtimePatch) -> Result<(), Report> {
        // A transport failure can follow partial delivery. Duplicates are safe
        // because Updates hydrate current state and Deleted is terminal.
        Retry::start(
            [Duration::from_millis(250), Duration::from_secs(1)].into_iter(),
            || self.service.notify_users(vec![patch.clone()]),
        )
        .await
        .map(drop)
    }
}

impl<S: SoupRealtimeService, A: UserAccessExpander> WorkRegistrationSignal
    for SoupWorkRegistrationSignal<S, A>
{
    async fn session_changed(&self, session: AgentSessionId) -> Result<(), Report> {
        self.session_changed_for(session, Vec::new()).await
    }
}

impl<S: SoupRealtimeService, A: UserAccessExpander> SessionListSignal
    for SoupWorkRegistrationSignal<S, A>
{
    #[tracing::instrument(skip(self, viewers), fields(agent.session.id = %session, viewer_count = viewers.len() as i64), err)]
    async fn session_changed_for(
        &self,
        session: AgentSessionId,
        viewers: SessionViewers,
    ) -> Result<(), Report> {
        self.notify_session(
            SoupRealtimePatch::for_entity(Patch::Updated(
                EntityType::AgentSession.with_entity_string(session.to_string()),
            ))
            .with_named_recipients(viewers),
        )
        .await
    }

    #[tracing::instrument(skip(self), fields(agent.session.id = %session), err)]
    async fn viewers_before_delete(
        &self,
        session: AgentSessionId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let entity = EntityType::AgentSession.with_entity_string(session.to_string());
        Ok(self
            .access
            .expand_user_access(&[entity])
            .await?
            .into_iter()
            .flat_map(|audience| audience.users)
            .collect())
    }

    #[tracing::instrument(skip(self, viewers), fields(agent.session.id = %session, viewer_count = viewers.len() as i64), err)]
    async fn session_deleted(
        &self,
        session: AgentSessionId,
        viewers: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Report> {
        self.notify_session(SoupRealtimePatch::only_for(
            Patch::Deleted(EntityType::AgentSession.with_entity_string(session.to_string())),
            viewers,
        ))
        .await
    }
}
