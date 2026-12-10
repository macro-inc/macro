use email_types::{
    api::refresh::RefreshEmailEvent,
    service::{
        backfill::{BackfillOperation, BackfillPubsubMessage, InitPayload, JobScopedPayload},
        pubsub::{LinkManagerMessage, LinkManagerSender},
    },
};
use uuid::Uuid;
use {email_core::mailbox::MailboxError, email_core::mailbox::lifecycle::*};

pub(crate) mod inbox_sync;

use authentication_service_rpc::api::{MicrosoftGrantBinding, ReleasedMicrosoftGrant};
use authentication_service_rpc::client::AuthRpcClient;
use authentication_service_rpc::{AccountLinks, ErrorCode, ProviderTokens};
use email_api_client_core::models::{AccessToken, EmailApiError, MailboxAccess, ProviderId};
use email_api_client_core::ports::{MailboxWatchClient, ScopedMailboxRepository};

pub struct InboxLifecycleClients {
    pub imap: std::sync::Arc<dyn imap_engine_core::inbound_ports::ImapAccounts>,
    pub outlook: email_api_client_outbound::OutlookApiClientRepository,
    pub auth: AuthRpcClient,
    pub queue: sqs_client::SQS,
    pub gateway: connection_gateway_client::client::ConnectionGatewayClient,
}
impl InboxLifecycleEffects for InboxLifecycleClients {
    async fn apply(&self, link: Uuid, effect: &InboxLifecycleEffect) -> Result<(), MailboxError> {
        match effect {
            InboxLifecycleEffect::DisconnectImap {
                sync_generation,
                grant_generation,
            } => {
                match self
                    .imap
                    .disconnect(imap_engine_core::models::Binding {
                        link_id: link,
                        sync_generation: imap_engine_core::models::SyncGeneration::new(
                            *sync_generation,
                        ),
                        grant_generation: imap_engine_core::models::GrantGeneration::new(
                            *grant_generation,
                        ),
                    })
                    .await
                {
                    Ok(()) | Err(imap_engine_core::models::Error::NotFound) => Ok(()),
                    Err(error) => Err(super::email_api::imap::error(error).into()),
                }
            }
            InboxLifecycleEffect::GmailHistory { work } => self
                .queue
                .enqueue_gmail_inbox_sync_notification(history_work_message(link, work))
                .await
                .map_err(|_| MailboxError::Persistence),
            InboxLifecycleEffect::GmailHistoryBatch { work } => {
                let messages: Vec<_> = work
                    .iter()
                    .map(|item| history_work_message(link, item))
                    .collect();
                self.queue
                    .enqueue_gmail_inbox_sync_notifications_batch(&messages)
                    .await
                    .map_err(|_| MailboxError::Persistence)
            }

            InboxLifecycleEffect::CleanupMicrosoftWatches {
                grant_generation,
                sync_generation,
                attempt_ids,
                provider_ids,
            } => {
                let token = match self
                    .auth
                    .microsoft_disconnect_token(MicrosoftGrantBinding {
                        link_id: link,
                        generation: *grant_generation,
                        sync_generation: *sync_generation,
                    })
                    .await
                {
                    Ok(token) => AccessToken::new(token.access_token),
                    Err(error)
                        if matches!(
                            error.code(),
                            Some(
                                ErrorCode::ReauthorizationRequired
                                    | ErrorCode::Forbidden
                                    | ErrorCode::NotFound
                            )
                        ) =>
                    {
                        return Ok(());
                    }
                    Err(_) => return Err(MailboxError::Persistence),
                };
                let provider = self.outlook.for_mailbox(MailboxAccess {
                    link_id: link,
                    grant_generation: *grant_generation,
                    sync_generation: *sync_generation,
                });
                let watches = match provider.watches(&token).await {
                    Ok(watches) => watches,
                    Err(EmailApiError::AuthRequired | EmailApiError::Forbidden) => {
                        return Ok(());
                    }
                    Err(error) => return Err(error.into()),
                };
                for watch in watches {
                    let attempt = url::Url::parse(&watch.notification_url)
                        .ok()
                        .and_then(|url| {
                            let path = url.path();
                            path.strip_prefix("/outlook/webhook/")
                                .or_else(|| path.rsplit_once("/outlook/webhook/").map(|(_, id)| id))
                                .and_then(|id| Uuid::parse_str(id).ok())
                        });
                    if provider_ids
                        .iter()
                        .any(|id| id == watch.subscription.id.as_str())
                        || attempt.is_some_and(|id| attempt_ids.contains(&id))
                    {
                        match provider.remove_watch(&token, &watch.subscription.id).await {
                            Ok(())
                            | Err(EmailApiError::AuthRequired | EmailApiError::Forbidden) => {}
                            Err(error) => return Err(error.into()),
                        }
                    }
                }
                // DELETE is idempotent, including subscriptions omitted by a paged listing.
                for id in provider_ids {
                    match provider
                        .remove_watch(&token, &ProviderId::new(id.clone())?)
                        .await
                    {
                        Ok(()) | Err(EmailApiError::AuthRequired | EmailApiError::Forbidden) => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                Ok(())
            }
            InboxLifecycleEffect::RevokeMicrosoftGrant {
                grant_id,
                generation,
                owner,
            } => self
                .auth
                .revoke_microsoft_grant(ReleasedMicrosoftGrant {
                    grant_id: *grant_id,
                    generation: *generation,
                    owner: owner.clone(),
                })
                .await
                .map_err(|_| MailboxError::Persistence),
            InboxLifecycleEffect::DeleteMailbox { reason } => self
                .queue
                .enqueue_link_manager_notification(
                    LinkManagerMessage::DeleteLink {
                        link_id: link,
                        deletion_reason: *reason,
                    },
                    LinkManagerSender::Event,
                )
                .await
                .map_err(|_| MailboxError::Persistence),
            InboxLifecycleEffect::GmailBackfill { job_id } => self
                .queue
                .enqueue_email_backfill_message(BackfillPubsubMessage {
                    backfill_operation: BackfillOperation::Init(JobScopedPayload {
                        link_id: link,
                        job_id: *job_id,
                        payload: InitPayload {},
                    }),
                })
                .await
                .map_err(|_| MailboxError::Persistence),
            InboxLifecycleEffect::AccessRemoved { viewer } => {
                if cfg!(feature = "connection_gateway") {
                    let payload =
                        serde_json::to_value(RefreshEmailEvent::LinkRemoved { link_id: link })
                            .map_err(|_| MailboxError::Persistence)?;
                    self.gateway
                        .refresh_email(viewer, payload)
                        .await
                        .map_err(|_| MailboxError::Persistence)?;
                }
                Ok(())
            }
        }
    }
}

fn history_work_message(
    link_id: Uuid,
    work: &email_core::mailbox::gmail_history::HistoryWork,
) -> email_types::gmail::inbox_sync::InboxSyncPubsubMessage {
    use email_core::mailbox::gmail_history::HistoryWork;
    use email_types::gmail::inbox_sync::{
        DeleteMessagePayload, InboxSyncOperation, InboxSyncPubsubMessage, UpdateLabelsPayload,
        UpsertMessagePayload,
    };
    let operation = match work {
        HistoryWork::Upsert { provider_id } => {
            InboxSyncOperation::UpsertMessage(UpsertMessagePayload {
                provider_message_id: provider_id.clone(),
            })
        }
        HistoryWork::Delete { provider_id } => {
            InboxSyncOperation::DeleteMessage(DeleteMessagePayload {
                provider_message_id: provider_id.clone(),
            })
        }
        HistoryWork::Labels { provider_id } => {
            InboxSyncOperation::UpdateLabels(UpdateLabelsPayload {
                provider_message_id: provider_id.clone(),
            })
        }
    };
    InboxSyncPubsubMessage { link_id, operation }
}

#[cfg(test)]
mod test {
    use super::*;
    use email_core::mailbox::gmail_history::HistoryWork;
    use email_types::gmail::inbox_sync::{
        DeleteMessagePayload, InboxSyncOperation, InboxSyncPubsubMessage, UpdateLabelsPayload,
        UpsertMessagePayload,
    };

    #[test]
    fn history_work_maps_each_operation_for_single_and_batched_effects() {
        let link_id = Uuid::from_u128(0x42);
        let work = [
            HistoryWork::Upsert {
                provider_id: "m-upsert".into(),
            },
            HistoryWork::Delete {
                provider_id: "m-delete".into(),
            },
            HistoryWork::Labels {
                provider_id: "m-labels".into(),
            },
        ];

        let messages: Vec<InboxSyncPubsubMessage> = work
            .iter()
            .map(|item| history_work_message(link_id, item))
            .collect();

        assert_eq!(messages.len(), 3);
        assert!(messages.iter().all(|m| m.link_id == link_id));
        assert!(matches!(
            &messages[0].operation,
            InboxSyncOperation::UpsertMessage(UpsertMessagePayload { provider_message_id })
                if provider_message_id == "m-upsert"
        ));
        assert!(matches!(
            &messages[1].operation,
            InboxSyncOperation::DeleteMessage(DeleteMessagePayload { provider_message_id })
                if provider_message_id == "m-delete"
        ));
        assert!(matches!(
            &messages[2].operation,
            InboxSyncOperation::UpdateLabels(UpdateLabelsPayload { provider_message_id })
                if provider_message_id == "m-labels"
        ));
    }
}
