//! `aiUsageUpdates`: the authenticated user's own AI usage, pushed.

#[cfg(test)]
mod test;

use ai_billing::domain::{AiUsagePush, AiUsageSubscriptionService, UsageSnapshot};
use async_graphql::{Context, Json, SimpleObject, Subscription};
use futures::{Stream, StreamExt as _};
use graphql_common::require_authenticated_user;
use std::sync::Arc;

/// Where `aiUsageUpdates` gets its pushes: request data the composition root
/// fills, so the schema needs no type parameter for it.
#[derive(Clone)]
pub struct AiUsageSubscriptions(Arc<dyn AiUsageSubscriptionService>);

/// Request data for `aiUsageUpdates`, over `service`.
pub fn ai_usage_subscriptions(service: impl AiUsageSubscriptionService) -> AiUsageSubscriptions {
    AiUsageSubscriptions(Arc::new(service))
}

/// The subscriber's AI usage position, changed.
#[derive(SimpleObject)]
pub struct GraphqlAiUsageUpdate {
    /// The position, exactly as `GET /ai-billing/summary` answers it (its
    /// snake_case fields), so a client replaces the summary it holds.
    pub snapshot: Json<UsageSnapshot>,
    /// W3C `traceparent` of the server span that read it, joining the write
    /// that changed it, for the client span that applies it.
    pub traceparent: Option<String>,
}

impl From<AiUsagePush> for GraphqlAiUsageUpdate {
    fn from(push: AiUsagePush) -> Self {
        Self {
            traceparent: ai_usage::outbound::usage_changes::traceparent_of(&push.span),
            snapshot: Json(push.snapshot),
        }
    }
}

/// Root GraphQL adapter for live AI usage.
#[derive(Default)]
pub struct AiUsageSubscriptionRoot;

#[Subscription]
impl AiUsageSubscriptionRoot {
    /// The authenticated user's AI usage position each time it changes, from
    /// now on: their usage or a teammate's on a shared account, credits,
    /// settlement, billing settings, plan, or the period resetting. The first
    /// position is not pushed; read the summary when the subscription starts
    /// and again after a reconnect.
    async fn ai_usage_updates(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<impl Stream<Item = GraphqlAiUsageUpdate> + 'static> {
        let user = require_authenticated_user(ctx)?;
        let subscriptions = ctx.data::<AiUsageSubscriptions>()?;
        // Only ever the caller's own account: the stream computes nothing
        // but this user's position.
        Ok(subscriptions
            .0
            .subscribe(user)
            .map(GraphqlAiUsageUpdate::from))
    }
}
