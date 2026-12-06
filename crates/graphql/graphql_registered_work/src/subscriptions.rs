use std::marker::PhantomData;

use async_graphql::{Context, ID, Subscription};
use futures::Stream;
use graphql_common::require_authenticated_user;
use graphql_soup::SoupEntityEdges;

use crate::objects::GraphqlRegisteredWorkPatch;

/// Root GraphQL adapter for the removed registered work subscription.
pub struct RegisteredWorkSubscriptionRoot<E>(PhantomData<fn() -> E>);

impl<E> Default for RegisteredWorkSubscriptionRoot<E> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

#[Subscription]
impl<E: SoupEntityEdges> RegisteredWorkSubscriptionRoot<E> {
    /// Changes to the removed registered work of `accountIds`. Never sends and
    /// never ends, so clients built before the removal neither show work nor
    /// resubscribe in a loop.
    #[graphql(
        deprecation = "Registered work was removed; this never sends. Remove after 2027-01-05."
    )]
    async fn registered_work_updates(
        &self,
        ctx: &Context<'_>,
        account_ids: Vec<ID>,
    ) -> async_graphql::Result<
        impl Stream<Item = async_graphql::Result<Vec<GraphqlRegisteredWorkPatch<E>>>> + 'static,
    > {
        // Kept only so documents from older clients validate.
        let _ = account_ids;
        require_authenticated_user(ctx)?;
        Ok(futures::stream::pending())
    }
}
