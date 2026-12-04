//! Delivery of committed vault access-request events: an inbox notification
//! to reviewers for a new request, and a private `macro.passwords` hint to the
//! requesting agent for a resolution. Neither grants anything.
use macro_event_broker_core::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use model_notifications::PasswordAccessRequestedMetadata;
use password_events::{
    AccessRequestResolution, AccessRequestResolvedMetadata, CredentialChangedMetadata,
    CredentialNeed, CredentialRequestAnsweredMetadata, CredentialRequestOutcome,
    CredentialRequestedMetadata, PasswordMacroEvent,
};
use passwords_core::agent::credential_request;
use passwords_core::agent::credential_request::CredentialRequestStatus;
use passwords_core::agent::ports::CredentialRequestEvent;
use passwords_core::agent::ports::CredentialRequestEventKind;
use std::{collections::HashSet, sync::Arc};
use {
    notification_core::models::SendNotificationRequestBuilder,
    notification_core::service::NotificationIngress,
};
use {
    passwords_core::agent::StoredRequestStatus, passwords_core::agent::ports::AccessEvent,
    passwords_core::agent::ports::AccessEventSink, passwords_core::agent::ports::CredentialEvent,
    passwords_core::models::Error,
};

/// Adapters are supplied by main, not constructed across crate boundaries.
pub struct PasswordAccessDelivery<I, B> {
    pub ingress: Arc<I>,
    pub broker: B,
}

#[async_trait::async_trait]
impl<I: NotificationIngress + Send + Sync + 'static, B: MacroEventBroker> AccessEventSink
    for PasswordAccessDelivery<I, B>
{
    #[tracing::instrument(name = "passwords.agent.events.deliver_one", skip_all, fields(event_id = %event.id, team_id = %event.team.0, item_id = %event.item.0, request_id = %event.request_id), err)]
    async fn deliver(&self, event: &AccessEvent) -> Result<(), Error> {
        let status = match event.status {
            StoredRequestStatus::Pending => return self.notify_reviewers(event).await,
            StoredRequestStatus::Approved => AccessRequestResolution::Approved,
            StoredRequestStatus::Denied => AccessRequestResolution::Denied,
            StoredRequestStatus::Revoked => AccessRequestResolution::Revoked,
        };
        let published = self
            .broker
            .send_event(&PasswordMacroEvent::access_request_resolved(
                event.id,
                AccessRequestResolvedMetadata {
                    recipient_user_id: event.agent.clone(),
                    team_id: event.team.0,
                    item_id: event.item.0,
                    request_id: event.request_id,
                    status,
                },
            ))
            .map_err(|_| Error::Unavailable)?;
        match published.await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Error::Unavailable),
        }
    }

    #[tracing::instrument(name = "passwords.agent.events.credential_changed", skip_all, fields(event_id = %event.id, team_id = %event.team.0, item_id = %event.item.0), err)]
    async fn deliver_credential_changed(&self, event: &CredentialEvent) -> Result<(), Error> {
        let published = self
            .broker
            .send_event(&PasswordMacroEvent::credential_changed(
                event.id,
                CredentialChangedMetadata {
                    recipient_user_id: event.agent.clone(),
                    team_id: event.team.0,
                    item_id: event.item.0,
                },
            ))
            .map_err(|_| Error::Unavailable)?;
        match published.await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Error::Unavailable),
        }
    }

    #[tracing::instrument(name = "passwords.agent.credential_request.deliver_one", skip_all, fields(event_id = %event.id, team_id = %event.request.team.0, request_id = %event.request.id), err)]
    async fn deliver_credential_request(
        &self,
        event: &CredentialRequestEvent,
    ) -> Result<(), Error> {
        let request = &event.request;
        let published = match event.kind {
            CredentialRequestEventKind::Created => PasswordMacroEvent::credential_requested(
                event.id,
                CredentialRequestedMetadata {
                    agent_user_id: request.agent.clone(),
                    team_id: request.team.0,
                    request_id: request.id,
                    channel_id: request.channel,
                    need: match request.need {
                        credential_request::CredentialNeed::Login => CredentialNeed::Login,
                        credential_request::CredentialNeed::Card => CredentialNeed::Card,
                        credential_request::CredentialNeed::Code => CredentialNeed::Code,
                        credential_request::CredentialNeed::ApiKey => CredentialNeed::ApiKey,
                    },
                    host: request.host.clone(),
                    purpose: request.purpose.clone(),
                    expires_at: request.expires_at,
                    addressed_to: request.addressed_to.clone(),
                },
            ),
            CredentialRequestEventKind::Answered => {
                let status = match request.status {
                    CredentialRequestStatus::Answered => CredentialRequestOutcome::Answered,
                    CredentialRequestStatus::PendingReview => {
                        CredentialRequestOutcome::PendingReview
                    }
                    CredentialRequestStatus::Declined => CredentialRequestOutcome::Declined,
                    // Settled states are final; anything else was never settled.
                    CredentialRequestStatus::Open | CredentialRequestStatus::Expired => {
                        return Err(Error::Invalid);
                    }
                };
                PasswordMacroEvent::credential_request_answered(
                    event.id,
                    CredentialRequestAnsweredMetadata {
                        recipient_user_id: request.agent.clone(),
                        team_id: request.team.0,
                        request_id: request.id,
                        status,
                        item_id: request.item.map(|item| item.0),
                    },
                )
            }
        };
        let published = self
            .broker
            .send_event(&published)
            .map_err(|_| Error::Unavailable)?;
        match published.await {
            Ok(Ok(())) => Ok(()),
            _ => Err(Error::Unavailable),
        }
    }
}

impl<I: NotificationIngress, B> PasswordAccessDelivery<I, B> {
    async fn notify_reviewers(&self, event: &AccessEvent) -> Result<(), Error> {
        let recipients: HashSet<MacroUserIdStr<'static>> =
            event.reviewers.iter().cloned().collect();
        if recipients.is_empty() {
            return Ok(());
        }
        self.ingress
            .send_notification(
                SendNotificationRequestBuilder {
                    // The owning team is the notification's entity; the item and
                    // request ids in the metadata key its row and its click target.
                    notification_entity: entity_kind::EntityType::Team
                        .with_entity_string(event.team.0.to_string()),
                    secondary_notification_entity: None,
                    sender_id: Some(event.agent.clone()),
                    recipient_ids: recipients,
                    notification: PasswordAccessRequestedMetadata {
                        request_id: event.request_id,
                        team_id: event.team.0,
                        item_id: event.item.0,
                        item_name: event.item_name.clone(),
                    },
                }
                .into_request_with_id(event.id)
                .with_conn_gateway(),
            )
            .await
            .map(|_| ())
            .map_err(|_| Error::Unavailable)
    }
}
