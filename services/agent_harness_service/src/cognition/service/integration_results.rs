//! How users' connects finished, published on `macro.integrations` so the
//! user's open apps hear it instead of polling.
//!
//! The connectors report each result through their result hook; this maps it
//! to the topic's event. Events are hints for the user's apps, never grants.

#[cfg(test)]
mod test;

use connectors::inbound::{ConnectOutcome, ConnectResult, ResultHook, dto::key_string};
use integration_events::{ConnectFinishedMetadata, IntegrationMacroEvent};
use macro_event_broker::MacroEventBroker;
use std::sync::Arc;

/// Publishes connect results through the host's broker.
#[derive(Clone)]
pub struct IntegrationResults<B> {
    broker: B,
}

impl<B: MacroEventBroker + Clone + Send + Sync + 'static> IntegrationResults<B> {
    /// Results published through `broker`.
    pub fn new(broker: B) -> Self {
        Self { broker }
    }

    /// Publish `result`. Delivery continues in the broker's own task, which
    /// logs failures, so a slow or refusing broker never delays or fails the
    /// connect it reports.
    pub fn publish(&self, result: ConnectResult) {
        let event = IntegrationMacroEvent::connect_finished(ConnectFinishedMetadata {
            user_id: result.user,
            connector_key: key_string(&result.key),
            outcome: match result.outcome {
                ConnectOutcome::Connected => integration_events::ConnectOutcome::Connected,
                ConnectOutcome::Failed => integration_events::ConnectOutcome::Failed,
                ConnectOutcome::Rejected => integration_events::ConnectOutcome::Rejected,
            },
            reason: result.reason,
        });
        drop(self.broker.send_event(&event).inspect_err(|error| {
            tracing::error!(error = ?error, "failed to schedule a connect result event");
        }));
    }

    /// A connectors result hook that publishes each result.
    pub fn hook(&self) -> ResultHook {
        let results = self.clone();
        Arc::new(move |result: ConnectResult| {
            results.publish(result);
            Box::pin(async {})
        })
    }
}
