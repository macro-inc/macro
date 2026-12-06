//! `mail.received` and the `mail.changed` hint on the `macro.agent_mail`
//! Kafka topic.

use agent_mail_events::{AgentMailMacroEvent, MailChangedMetadata, MailReceivedMetadata};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use {macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEventBroker};

use agent_mailbox_core::models::{ProviderMessageId, UnpublishedMail};
use agent_mailbox_core::ports::{MailChanges, MailEvents};

/// Publishes received mail and index change hints through the service's
/// event broker.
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
    async fn received(&self, unpublished: &UnpublishedMail) -> Result<(), Self::Err> {
        let mail = &unpublished.mail;
        let event = AgentMailMacroEvent::received(
            unpublished.event_id,
            MailReceivedMetadata {
                recipient_user_id: mail.agent.clone(),
                message_id: mail.message.0.clone(),
                received_at: mail.received_at,
                injection_risk: mail.injection_risk,
                expected_from_domain: mail.expected_from_domain.clone().map(String::from),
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

impl<Broker: MacroEventBroker> MailChanges for BrokerMailEvents<Broker> {
    /// Hands the hint to the broker without waiting for Kafka; the broker
    /// logs a publish that fails later. The record carries this span's trace,
    /// so a live view's delivery links back to the change.
    fn changed(&self, agent: &MacroUserIdStr<'_>, messages: &[ProviderMessageId]) {
        let span = tracing::info_span!(
            "agent_mailbox.mail_changed.publish",
            agent_id = %agent_credentials::telemetry_id(agent.as_ref()),
            message_count = messages.len(),
        );
        let _entered = span.enter();
        let event = AgentMailMacroEvent::changed(MailChangedMetadata {
            recipient_user_id: agent.clone().into_owned(),
            message_ids: messages.iter().map(|message| message.0.clone()).collect(),
        });
        if let Err(error) = self.broker.send_event(&event) {
            tracing::warn!(error = ?error, "mail.changed hint was not published");
        }
    }
}

/// Tells no live view: for callers that change no index entry an admin
/// watches (the operator tool's release).
pub struct NoMailChanges;

impl MailChanges for NoMailChanges {
    fn changed(&self, _agent: &MacroUserIdStr<'_>, _messages: &[ProviderMessageId]) {}
}
