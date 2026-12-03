//! `mail.received` on the `macro.agent_mail` Kafka topic.

use agent_mail_events::{AgentMailMacroEvent, MailReceivedMetadata};
use {macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEventBroker};

use agent_mailbox_core::models::ReceivedMail;
use agent_mailbox_core::ports::MailEvents;

/// Publishes received mail through the service's event broker.
pub struct BrokerMailEvents<Broker> {
    broker: Broker,
}

impl<Broker> BrokerMailEvents<Broker> {
    /// Publish through `broker`.
    pub fn new(broker: Broker) -> Self {
        Self { broker }
    }
}

/// Publishing failed or did not finish.
#[derive(Debug, thiserror::Error)]
#[error("could not publish mail.received")]
pub struct PublishFailed(#[source] Option<EventBrokerError>);

impl<Broker: MacroEventBroker> MailEvents for BrokerMailEvents<Broker> {
    type Err = PublishFailed;

    /// Waits for the publish, so the outbox marks only what Kafka took. The
    /// current span (the relay's, parented on the delivery) travels in the
    /// record's trace headers.
    async fn received(&self, mail: &ReceivedMail) -> Result<(), Self::Err> {
        let event = AgentMailMacroEvent::received(
            mail.event_id,
            MailReceivedMetadata {
                recipient_user_id: mail.agent.clone(),
                message_id: mail.message.0.clone(),
                received_at: mail.received_at,
                injection_risk: mail.injection_risk,
                traceparent: agent_mailbox_core::trace_context::current(),
            },
        );
        let published = self
            .broker
            .send_event(&event)
            .map_err(|error| PublishFailed(Some(error)))?;
        match published.await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(PublishFailed(Some(error))),
            Err(_) => Err(PublishFailed(None)),
        }
    }
}
