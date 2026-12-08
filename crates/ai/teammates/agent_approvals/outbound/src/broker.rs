//! Committed approval facts on the `macro.agent_approvals` Kafka topic.
use agent_approval_events::{
    AgentApprovalAnsweredMetadata, AgentApprovalMacroEvent, AgentApprovalOutcome,
    AgentApprovalRequestedMetadata,
};
use agent_approvals_core::{
    models::ApprovalStatus,
    ports::{ApprovalError, ApprovalEvent, ApprovalEventKind, ApprovalEventSink},
};
use macro_event_broker_core::MacroEventBroker;

/// Publishes approval facts through the service's event broker.
pub struct BrokerApprovalEvents<Broker> {
    broker: Broker,
}

impl<Broker> BrokerApprovalEvents<Broker> {
    /// Publish through `broker`.
    pub fn new(broker: Broker) -> Self {
        Self { broker }
    }
}

#[async_trait::async_trait]
impl<Broker: MacroEventBroker + Send + Sync> ApprovalEventSink for BrokerApprovalEvents<Broker> {
    /// Waits for the publish, so the outbox marks only what Kafka took.
    #[tracing::instrument(
        name = "agent_approvals.deliver_one",
        skip_all,
        err,
        fields(event_id = %event.id, request_id = %event.request.id, kind = ?event.kind)
    )]
    async fn deliver(&self, event: &ApprovalEvent) -> Result<(), ApprovalError> {
        let request = &event.request;
        let published = match event.kind {
            ApprovalEventKind::Created => AgentApprovalMacroEvent::requested(
                event.id,
                AgentApprovalRequestedMetadata {
                    agent_user_id: request.agent.clone(),
                    team_id: request.team,
                    request_id: request.id,
                    channel_id: request.channel,
                    danger: request.danger,
                    purpose: request.purpose.clone(),
                    screenshot: request.screenshot.clone(),
                    expires_at: request.expires_at,
                    addressed_to: request.addressed_to.clone(),
                },
            ),
            ApprovalEventKind::Answered => {
                let status = match request.status {
                    ApprovalStatus::Approved => AgentApprovalOutcome::Approved,
                    ApprovalStatus::Declined => AgentApprovalOutcome::Declined,
                    // Answers are final; anything else was never answered.
                    ApprovalStatus::Open | ApprovalStatus::Expired => {
                        return Err(ApprovalError::Invalid);
                    }
                };
                AgentApprovalMacroEvent::answered(
                    event.id,
                    AgentApprovalAnsweredMetadata {
                        recipient_user_id: request.agent.clone(),
                        team_id: request.team,
                        request_id: request.id,
                        status,
                    },
                )
            }
        };
        let published = self
            .broker
            .send_event(&published)
            .map_err(|_| ApprovalError::Unavailable)?;
        match published.await {
            Ok(Ok(())) => Ok(()),
            _ => Err(ApprovalError::Unavailable),
        }
    }
}
