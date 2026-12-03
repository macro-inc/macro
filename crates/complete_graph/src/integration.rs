//! The `integrationConnectResults` subscription: how the authenticated
//! user's connects finish. Its source is request data the composition root
//! fills, so the schema needs no type parameter for it.

#[cfg(test)]
mod test;

use std::sync::Arc;

use async_graphql::futures_util::{Stream, StreamExt as _};
use async_graphql::{Context, Enum, SimpleObject, Subscription};
use graphql_common::require_authenticated_user;
use integration_realtime::{ConnectFinishedMetadata, ConnectResultSubscriptions};

/// The fan-out an `integrationConnectResults` subscription draws from.
#[derive(Clone)]
pub struct IntegrationConnectResults(Arc<dyn ConnectResultSubscriptions>);

/// Request data for connect result subscriptions, over `service`.
pub fn integration_connect_results(
    service: impl ConnectResultSubscriptions,
) -> IntegrationConnectResults {
    IntegrationConnectResults(Arc::new(service))
}

/// How one of the user's connects finished.
#[derive(SimpleObject)]
#[graphql(name = "IntegrationConnectResult")]
pub struct GraphqlIntegrationConnectResult {
    /// The app or server, as the connectors key string (`app/slack`).
    connector_key: String,
    /// How it finished.
    outcome: GraphqlIntegrationConnectOutcome,
    /// A short machine code for a failure or rejection, never vendor text.
    reason: Option<String>,
}

impl From<ConnectFinishedMetadata> for GraphqlIntegrationConnectResult {
    fn from(result: ConnectFinishedMetadata) -> Self {
        Self {
            connector_key: result.connector_key,
            outcome: result.outcome.into(),
            reason: result.reason,
        }
    }
}

/// How a connect finished.
#[derive(Enum, Copy, Clone, Eq, PartialEq)]
#[graphql(
    name = "IntegrationConnectOutcome",
    remote = "integration_realtime::ConnectOutcome"
)]
pub enum GraphqlIntegrationConnectOutcome {
    /// The connection is recorded and counts for the user.
    Connected,
    /// The flow ended without a usable connection.
    Failed,
    /// The user or the vendor declined the authorization.
    Rejected,
}

/// Root GraphQL adapter for connect result subscriptions.
pub struct IntegrationSubscriptionRoot;

#[Subscription]
impl IntegrationSubscriptionRoot {
    /// How the authenticated user's connects of apps and servers finish, from
    /// now on: one result per finished connect. Start it before opening a
    /// connect page; a client that was disconnected may have missed a result
    /// and reads the connection itself.
    async fn integration_connect_results(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<
        impl Stream<Item = async_graphql::Result<GraphqlIntegrationConnectResult>> + 'static,
    > {
        let user_id = require_authenticated_user(ctx)?;
        let results = ctx
            .data::<IntegrationConnectResults>()?
            .0
            .subscribe(user_id);

        // The fan-out ends the stream after a missed-results error, so the
        // client resubscribes and reads its connections.
        Ok(results.map(|result| {
            result
                .map(GraphqlIntegrationConnectResult::from)
                .map_err(|missed| {
                    tracing::warn!(error = %missed, "closing a connect results subscription");
                    async_graphql::Error::new(missed.to_string())
                })
        }))
    }
}
