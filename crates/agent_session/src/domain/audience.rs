//! Select stream recipients using current session access, including document inheritance.

use super::{
    model::AgentSessionId,
    ports::{AgentSessionRepo, SessionViewAccess},
};
use entity_access::domain::{
    models::{AccessError, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
};
use futures::{StreamExt, TryStreamExt, stream};
use macro_user_id::user_id::MacroUserIdStr;
use messages::domain::models::MessageParent;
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
        let session = self
            .repo
            .get(id)
            .await
            .map_err(|error| rootcause::report!(error))?;
        let mut candidates = self
            .subscriptions
            .candidates(id, session.thread_parent.as_ref())
            .await?;
        candidates.insert(session.owner_id.to_string());
        let session_id = id.to_string();
        let session_id = session_id.as_str();
        authorize_viewers(candidates, |user: MacroUserIdStr<'static>| async move {
            self.access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &user,
                    None,
                    session_id,
                    EntityType::AgentSession,
                )
                .await
                .map(drop)
        })
        .await
    }
}

async fn authorize_viewers<Fut>(
    candidates: HashSet<String>,
    authorize: impl Fn(MacroUserIdStr<'static>) -> Fut,
) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>
where
    Fut: Future<Output = Result<(), AccessError>>,
{
    const VIEWER_CHECKS_IN_FLIGHT: usize = 8;
    stream::iter(
        candidates
            .into_iter()
            .filter_map(|id| MacroUserIdStr::try_from(id).ok()),
    )
    .map(|user: MacroUserIdStr<'static>| {
        let check = authorize(user.clone());
        async move {
            match check.await {
                Ok(()) => Ok(Some(user)),
                Err(
                    AccessError::Unauthorized
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => Ok(None),
                Err(error) => Err(rootcause::report!(error).into()),
            }
        }
    })
    .buffer_unordered(VIEWER_CHECKS_IN_FLIGHT)
    .try_filter_map(|viewer: Option<MacroUserIdStr<'static>>| async move { Ok(viewer) })
    .try_collect()
    .await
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
