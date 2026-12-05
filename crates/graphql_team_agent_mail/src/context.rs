//! Request data the composition root supplies.

use std::{future::Future, pin::Pin, sync::Arc};

use entity_access::{
    domain::{
        models::{AdminTeamRole, EntityAccessReceipt},
        ports::EntityAccessService,
    },
    inbound::axum_extractors::user_team_receipt,
};
use macro_user_id::user_id::MacroUserIdStr;
use team_agents::domain::{
    models::TeamAgentError,
    oversight::{
        TeamAgentMail, TeamAgentMailCursor, TeamAgentMailEntry, TeamAgentMailIndexPage,
        TeamAgentMailbox, TeamAgentOversight,
    },
};

/// Object-safe forwarding future for the request's concrete services.
pub(crate) type ReadFuture<'a, T> =
    Pin<Box<dyn Future<Output = Result<T, TeamAgentError>> + Send + 'a>>;

/// The viewer's team-admin receipt: what every read needs.
pub trait TeamAgentMailAuthorizer: Send + Sync + 'static {
    /// The receipt for the viewer's team when they are its admin or owner;
    /// `None` for a member, or someone in no team.
    fn admin_receipt(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<EntityAccessReceipt<AdminTeamRole>>, TeamAgentError>> + Send;
}

impl<A: EntityAccessService> TeamAgentMailAuthorizer for A {
    async fn admin_receipt(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> Result<Option<EntityAccessReceipt<AdminTeamRole>>, TeamAgentError> {
        user_team_receipt::<AdminTeamRole, A>(self, viewer.clone())
            .await
            .map_err(|error| {
                TeamAgentError::Internal(rootcause::report!("team receipt: {error:?}"))
            })
    }
}

/// The oversight reads, as the viewer. Each one mints the viewer's admin
/// receipt first; anyone who is not their team's admin reads nothing.
pub(crate) trait TeamAgentMailReads: Send + Sync {
    fn mailbox(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
    ) -> ReadFuture<'_, TeamAgentMailbox>;

    fn index(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        after: Option<TeamAgentMailCursor>,
    ) -> ReadFuture<'_, TeamAgentMailIndexPage>;

    fn entry(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> ReadFuture<'_, TeamAgentMailEntry>;

    fn html(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> ReadFuture<'_, TeamAgentMail>;
}

/// Type-erased oversight stored in GraphQL request data.
#[derive(Clone)]
pub struct TeamAgentMailGraphqlContext(pub(crate) Arc<dyn TeamAgentMailReads>);

impl TeamAgentMailGraphqlContext {
    /// Erase the oversight service and the receipt minting, so request data
    /// does not carry their type parameters.
    pub fn new<O: TeamAgentOversight, A: TeamAgentMailAuthorizer>(
        oversight: Arc<O>,
        access: Arc<A>,
    ) -> Self {
        Self(Arc::new(OversightReads { oversight, access }))
    }
}

struct OversightReads<O, A> {
    oversight: Arc<O>,
    access: Arc<A>,
}

impl<O: TeamAgentOversight, A: TeamAgentMailAuthorizer> OversightReads<O, A> {
    async fn receipt(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> Result<EntityAccessReceipt<AdminTeamRole>, TeamAgentError> {
        self.access
            .admin_receipt(viewer)
            .await?
            .ok_or(TeamAgentError::NotFound)
    }
}

impl<O: TeamAgentOversight, A: TeamAgentMailAuthorizer> TeamAgentMailReads
    for OversightReads<O, A>
{
    fn mailbox(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
    ) -> ReadFuture<'_, TeamAgentMailbox> {
        Box::pin(async move {
            let receipt = self.receipt(&viewer).await?;
            self.oversight.mailbox(receipt, &agent).await
        })
    }

    fn index(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        after: Option<TeamAgentMailCursor>,
    ) -> ReadFuture<'_, TeamAgentMailIndexPage> {
        Box::pin(async move {
            let receipt = self.receipt(&viewer).await?;
            self.oversight.mail_index(receipt, &agent, after).await
        })
    }

    fn entry(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> ReadFuture<'_, TeamAgentMailEntry> {
        Box::pin(async move {
            let receipt = self.receipt(&viewer).await?;
            self.oversight
                .mail_entry(receipt, &agent, &message_id)
                .await
        })
    }

    fn html(
        &self,
        viewer: MacroUserIdStr<'static>,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> ReadFuture<'_, TeamAgentMail> {
        Box::pin(async move {
            let receipt = self.receipt(&viewer).await?;
            self.oversight
                .mail_message(receipt, &agent, &message_id)
                .await
        })
    }
}
