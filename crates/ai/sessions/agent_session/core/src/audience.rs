//! Select stream recipients using current session access, including document inheritance.

use super::{
    error::AgentSessionError,
    model::AgentSessionId,
    ports::{AgentSessionRepo, SessionViewAccess},
};
use entity_access_core::{
    models::{AccessError, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::models::MessageParent;
use std::collections::HashSet;

#[cfg(test)]
mod test;

/// Users tracking a session or a parent that renders its response chip.
pub trait SessionSubscriptions: Send + Sync + 'static {
    /// Subscription candidates are never authorization evidence.
    fn candidates(
        &self,
        id: AgentSessionId,
        parent: Option<&MessageParent>,
    ) -> impl Future<Output = Result<HashSet<String>, rootcause::Report>> + Send;
}

/// Authorized users who may receive session frames.
pub trait SessionAudience: Send + Sync + 'static {
    /// Select current viewers of a session.
    fn viewers(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>> + Send;
}

/// Includes the owner and currently authorized viewers watching either surface.
#[derive(Clone)]
pub struct AuthorizedSessionAudience<Repo, Access, Subscriptions> {
    repo: Repo,
    access: Access,
    subscriptions: Subscriptions,
}
impl<Repo, Access, Subscriptions> AuthorizedSessionAudience<Repo, Access, Subscriptions> {
    /// Compose persisted session facts, access capabilities, and subscriptions.
    pub fn new(repo: Repo, access: Access, subscriptions: Subscriptions) -> Self {
        Self {
            repo,
            access,
            subscriptions,
        }
    }
}
impl<Repo: AgentSessionRepo, Access: EntityAccessService, Subscriptions: SessionSubscriptions>
    SessionAudience for AuthorizedSessionAudience<Repo, Access, Subscriptions>
{
    async fn viewers(
        &self,
        id: AgentSessionId,
    ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
        // A session deleted after its event was queued has no one left to tell.
        let session = match self.repo.get(id).await {
            Ok(session) => session,
            Err(AgentSessionError::NotFound(_)) => return Ok(Vec::new()),
            Err(error) => return Err(rootcause::report!(error).into()),
        };
        let mut candidates = self
            .subscriptions
            .candidates(id, session.thread_parent.as_ref())
            .await?;
        candidates.insert(session.owner_id.to_string());
        let mut viewers = Vec::new();
        for candidate in candidates {
            let Ok(user) = MacroUserIdStr::try_from(candidate) else {
                continue;
            };
            match self
                .access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &user,
                    None,
                    &id.to_string(),
                    EntityType::AgentSession,
                )
                .await
            {
                Ok(_) => viewers.push(user),
                Err(
                    AccessError::Unauthorized
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => {}
                Err(error) => return Err(rootcause::report!(error).into()),
            }
        }
        Ok(viewers)
    }
}

/// Answers session view access through the entity access service, so a
/// preview sees the same link and inherited document access a read route does.
#[derive(Clone)]
pub struct EntityAccessSessionView<Access> {
    access: Access,
}

impl<Access> EntityAccessSessionView<Access> {
    /// Resolve view access with `access`.
    pub fn new(access: Access) -> Self {
        Self { access }
    }
}

impl<Access: EntityAccessService> SessionViewAccess for EntityAccessSessionView<Access> {
    fn can_view<'a>(
        &'a self,
        viewer: &'a MacroUserIdStr<'static>,
        session: AgentSessionId,
    ) -> std::pin::Pin<Box<dyn Future<Output = super::error::Result<bool>> + Send + 'a>> {
        Box::pin(async move {
            match self
                .access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    viewer,
                    None,
                    &session.to_string(),
                    EntityType::AgentSession,
                )
                .await
            {
                Ok(_) => Ok(true),
                Err(
                    AccessError::Unauthorized
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => Ok(false),
                Err(error) => Err(super::error::AgentSessionError::Unknown(error.into())),
            }
        })
    }
}
