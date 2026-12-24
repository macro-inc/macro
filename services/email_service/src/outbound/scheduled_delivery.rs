//! PostgreSQL and provider adapters for scheduled email delivery.
use crate::outbound::email_api::GmailApi;
use crate::outbound::inbox_source::inbox_source;
use crate::util::gmail::send::{
    attachment_snapshot::prepare_delivery_attachments, cleanup_draft_attachments,
    generate_email_threading_headers, threading_headers,
};
use anyhow::Context;
use chrono::Utc;
use email_api_client_core::models::{EmailApiError, PreparedSendMessage, SendRequest, SentIds};
use email_core::ports::EmailMessageEnqueuer as _;
use email_links_core::ports::LinkReads;
use email_types::service::{attachment::AttachmentDraft, link::Link, message::MessageToSend};
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use std::time::Instant;
use uuid::Uuid;
use {
    contacts_core::models::messages::ContactConnection, contacts_core::ports::ContactListIngress,
    contacts_core::ports::ContactsIngress,
};
use {
    email_core::events::EmailEventOrigin, email_core::events::EmailMacroEvent,
    email_core::events::MessageDeletedMetadata, email_core::events::MessageSentMetadata,
};
use {
    email_core::scheduled_delivery::ClaimedDelivery,
    email_core::scheduled_delivery::DELIVERY_LEASE_SECONDS,
    email_core::scheduled_delivery::DeliveryPause,
    email_core::scheduled_delivery::PREPARATION_RETRY_SECONDS,
    email_core::scheduled_delivery::PreparationError,
    email_core::scheduled_delivery::RECONCILIATION_DELAY_SECONDS,
    email_core::scheduled_delivery::ScheduledDeliveryRepo,
    email_core::scheduled_delivery::ScheduledMessageSender,
    email_core::scheduled_delivery::SubmissionError,
    email_core::scheduled_delivery::attachments::ApprovedAttachments,
    email_core::scheduled_delivery::attachments::AttachmentSnapshotMismatch,
};
use {
    email_core::scheduled_delivery::parent::PARENT_RETRY_SECONDS,
    email_core::scheduled_delivery::parent::ParentSchedule,
    email_core::scheduled_delivery::parent::waits_for_parent,
};
use {
    email_core::scheduled_delivery::state as delivery,
    email_core::scheduled_delivery::state::DeliveryClaim,
    email_core::scheduled_delivery::state::ProviderAcceptance,
};
use {
    email_core::send_attempt::PreparedSendContentUnavailable,
    email_core::send_attempt::SendSnapshot,
};
use {
    macro_event_broker_core::MacroEventBroker, macro_event_broker_core::MacroEventBrokerService,
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
};

use email_core::scheduled_delivery::identity::process_sent_message;

mod content;

/// Concrete worker adapters, wired by the scheduled worker's composition root.
pub struct ScheduledDeliveryAdapter<C = crate::composition::ContactsProducer> {
    pub db: sqlx::PgPool,
    pub forwarded_attachments: email_core::forwarded_attachments::ForwardedAttachmentService<
        crate::outbound::forwarded_attachments::PgForwardedAttachmentRepo,
    >,
    pub email_api: GmailApi,
    pub attachment_bytes:
        std::sync::Arc<dyn email_core::attachment_access::AuthorizedAttachmentBytes>,
    pub s3_client: s3_client::S3,
    pub attachment_bucket: String,
    pub macro_event_broker: MacroEventBrokerService<
        KafkaEventPublisher,
        macro_event_broker_outbound::spawner::TrackedSpawner,
    >,
    pub read_receipts: email_core::read_receipts::ReadReceiptService<
        email_outbound::read_receipts_pg::ReadReceiptPgRepository,
    >,
    /// Wakes a reply again once it has waited for the message it answers.
    pub scheduled_queue: sqs_client::SQS,
    pub contacts_ingress: std::sync::Arc<C>,
}

/// Context obtained only by winning an atomic database claim.
pub struct ScheduledClaim {
    link: Link,
    delivery: DeliveryClaim,
}

/// Provider result and attachment cleanup data retained until DB completion.
pub struct SentDelivery {
    message: MessageToSend,
    attachments: Option<Vec<AttachmentDraft>>,
}

impl<C> ScheduledDeliveryRepo for ScheduledDeliveryAdapter<C>
where
    C: ContactsIngress + ContactListIngress + 'static,
{
    type Claim = ScheduledClaim;
    type Sent = SentDelivery;

    #[tracing::instrument(skip(self), err)]
    async fn reconcile_deletion(&self, link_id: Uuid, message_id: Uuid) -> anyhow::Result<()> {
        let Some(link) = email_links_outbound::PgEmailLinks::new(self.db.clone())
            .link_by_id(link_id)
            .await?
        else {
            return Ok(());
        };
        if let Some(deleted) =
            email_core::scheduled_delivery::deletion::reconcile_deferred_deletion(
                &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
                link_id,
                message_id,
            )
            .await?
        {
            let _ = self.macro_event_broker.send_event(&EmailMacroEvent::message_deleted(MessageDeletedMetadata {
                link_id,
                owner: link.macro_id,
                message_id,
                provider_message_id: deleted.provider_id,
                thread_id: deleted.thread_id,
            })).inspect_err(|error| tracing::error!(error=?error, "failed to publish deferred email deletion"));
        }
        Ok(())
    }

    async fn try_claim(
        &self,
        link_id: Uuid,
        message_id: Uuid,
    ) -> anyhow::Result<Option<ClaimedDelivery<ScheduledClaim>>> {
        let Some(link) = email_links_outbound::PgEmailLinks::new(self.db.clone())
            .link_by_id(link_id)
            .await?
        else {
            return Ok(None);
        };
        if link.provider.uses_mailbox_framework() {
            // An unchanged schedule can come due during rollout without a
            // draft write. Route that one legacy row ahead of quiet drafts.
            // The mailbox coordinator still owns the lease and submission.
            sqlx::query!(
                r#"
                UPDATE email_mailbox_drafts d
                SET provider=l.provider
                FROM email_links l
                WHERE d.message_id=$1 AND d.link_id=$2 AND d.provider IS NULL
                    AND l.id=d.link_id AND l.provider IN ('IMAP','OUTLOOK')
                    AND d.state IN ('pending', 'running', 'synced')
                    AND EXISTS (
                        SELECT 1 FROM email_scheduled_messages s
                        WHERE s.message_id=d.message_id AND s.link_id=d.link_id
                            AND NOT s.sent AND s.send_time<=now()
                    )
                "#,
                message_id,
                link_id,
            )
            .execute(&self.db)
            .await?;
            return Ok(None);
        }
        Ok(
            delivery::claim_delivery(&email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db), link_id, message_id, DELIVERY_LEASE_SECONDS)
                .await?
                .map(|delivery| {
                    let now = Utc::now();
                    let mode = delivery.mode(now);
                    tracing::info!(event = "email_send.claim_acquired", %link_id, %message_id,
                        claim_id = %delivery.token.0,
                        reconcile = delivery.requires_reconciliation,
                        answer_recorded = delivery.accepted.is_some(),
                        mode = ?mode,
                        send_lateness_ms = (now - delivery.schedule.send_time).num_milliseconds().max(0),
                        "email delivery claim acquired");
                    ClaimedDelivery {
                        mode,
                        claim: ScheduledClaim { link, delivery },
                    }
                }),
        )
    }

    async fn begin_send(&self, claim: &ScheduledClaim) -> anyhow::Result<bool> {
        delivery::begin_submission(
            &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
            &claim.delivery,
            DELIVERY_LEASE_SECONDS,
        )
        .await
    }

    async fn record_acceptance(
        &self,
        claim: &ScheduledClaim,
        sent: &SentDelivery,
    ) -> anyhow::Result<bool> {
        let Some(provider_id) = sent.message.provider_id.clone() else {
            return Ok(false);
        };
        let acceptance = ProviderAcceptance {
            provider_id,
            provider_thread_id: sent.message.provider_thread_id.clone(),
        };
        delivery::record_acceptance(
            &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
            &claim.delivery,
            &acceptance,
        )
        .await
    }

    async fn release(&self, claim: &ScheduledClaim) -> anyhow::Result<()> {
        delivery::release_preparation(
            &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
            &claim.delivery,
            PREPARATION_RETRY_SECONDS,
        )
        .await
    }

    async fn await_parent(&self, claim: &ScheduledClaim) -> anyhow::Result<()> {
        delivery::release_preparation(
            &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
            &claim.delivery,
            PARENT_RETRY_SECONDS,
        )
        .await?;
        // If this is lost, the recovery scan queues the reply once its short lease ends.
        let _ = email_outbound::sqs_enqueuer::SqsEmailEnqueuer(self.scheduled_queue.clone())
            .enqueue_scheduled_message(
                claim.link.id,
                claim.delivery.schedule.message_id,
                Some(PARENT_RETRY_SECONDS),
            )
            .await
            .inspect_err(
                |error| tracing::warn!(error=?error, "failed to queue a waiting reply's next attempt"),
            );
        Ok(())
    }

    async fn pause(&self, claim: &ScheduledClaim, reason: DeliveryPause) -> anyhow::Result<()> {
        delivery::pause_delivery(
            &email_outbound::scheduled_delivery_pg::PgDeliveryStore(&self.db),
            &claim.delivery,
            reason == DeliveryPause::Unconfirmed,
            RECONCILIATION_DELAY_SECONDS,
        )
        .await
    }

    #[tracing::instrument(skip_all, fields(
        link_id = %claim.link.id,
        message_id = %claim.delivery.schedule.message_id,
        claim_id = %claim.delivery.token.0,
    ), err)]
    async fn complete(&self, claim: &ScheduledClaim, sent: SentDelivery) -> anyhow::Result<()> {
        let started = Instant::now();
        let ctx = self;
        let link = &claim.link;
        let data = &claim.delivery.schedule;
        let scheduled_message = &claim.delivery.schedule;
        let mut message_to_send = sent.message;
        let db_attachments = sent.attachments;
        let mut tx = ctx
            .db
            .begin()
            .await
            .context("Failed to begin transaction")?;

        email_threads_outbound::provider_identity::lock_provider_thread(
            tx.as_mut(),
            link.id,
            message_to_send
                .provider_thread_id
                .as_deref()
                .context("provider accepted send without a thread ID")?,
        )
        .await?;
        if !delivery::complete_delivery(
            &mut email_outbound::scheduled_delivery_pg::PgDeliveryTx(tx.as_mut()),
            &claim.delivery,
        )
        .await?
        {
            tracing::info!(
                event = "email_send.completion_fenced",
                "stale claim cannot persist email completion"
            );
            return Ok(());
        }
        let result = process_sent_message(
            &mut email_outbound::scheduled_delivery_pg::PgDeliveryTx(tx.as_mut()),
            &mut message_to_send,
        )
        .await;

        match result {
            Ok(_) => {
                tx.commit().await.context("Failed to commit transaction")?;
                tracing::info!(
                    event = "email_send.database_committed",
                    duration_ms = started.elapsed().as_millis() as u64,
                    delivery_lateness_ms = (Utc::now() - data.send_time).num_milliseconds().max(0),
                    "email delivery completion committed"
                );

                // Gmail accepted the send and the DB updates are committed:
                // publish the message_sent event resolving the earlier
                // message_send_queued. The actor was persisted on the scheduled
                // row at enqueue time; rows from before actor tracking decode to
                // `None` (no attribution).
                let actor = scheduled_message
                    .actor_id
                    .as_deref()
                    .and_then(|raw| MacroUserIdStr::parse_from_str(raw).ok())
                    .map(|actor| actor.into_owned());
                if let (Some(message_db_id), Some(thread_db_id)) =
                    (message_to_send.db_id, message_to_send.thread_db_id)
                {
                    agent_attribution::context::scope(
                        scheduled_message.agent_correlation_id,
                        async {
                            let _ = ctx
                        .macro_event_broker
                        .send_event(&EmailMacroEvent::message_sent(MessageSentMetadata {
                            link_id: link.id,
                            owner: link.macro_id.clone(),
                            actor,
                            message_id: message_db_id,
                            thread_id: thread_db_id,
                            provider_message_id: message_to_send
                                .provider_id
                                .clone()
                                .unwrap_or_default(),
                            provider_thread_id: message_to_send
                                .provider_thread_id
                                .clone()
                                .unwrap_or_default(),
                            subject: Some(message_to_send.subject.clone()),
                            to_emails: message_to_send
                                .to
                                .iter()
                                .flatten()
                                .map(|c| c.email.clone())
                                .collect(),
                            cc_emails: message_to_send
                                .cc
                                .iter()
                                .flatten()
                                .map(|c| c.email.clone())
                                .collect(),
                            origin: EmailEventOrigin::UserAction,
                            sent_at: Utc::now(),
                        }))
                        .inspect_err(
                            |error| tracing::error!(error=?error, "failed to publish email event"),
                        );
                        },
                    )
                    .await;
                }

                record_sent_contacts(ctx.contacts_ingress.as_ref(), link, &message_to_send).await;

                // Cleanup attachments in the background after successful send
                if let (Some(draft_id), Some(attachments)) = (message_to_send.db_id, db_attachments)
                {
                    let db = ctx.db.clone();
                    let link_id = link.id;
                    tokio::spawn(async move {
                        cleanup_draft_attachments(db, link_id, draft_id, attachments).await;
                    });
                }
            }
            Err(e) => {
                if let Err(rollback_err) = tx.rollback().await {
                    tracing::error!(
                        error = ?rollback_err,
                        link_id = ?data.link_id,
                        message_id = ?data.message_id,
                        "Failed to rollback transaction after marking messages as sent failure"
                    );
                }
                return Err(e);
            }
        }

        Ok(())
    }
}

/// Fully prepared MIME and persistence data; contains no provider side effects.
pub struct PreparedDelivery {
    provider: PreparedSendMessage,
    delivery: SentDelivery,
}

/// What preparation found: a message ready to send, or a reply that waits for
/// the message it answers.
enum Preparation {
    Ready(Box<PreparedDelivery>),
    AwaitingParent,
}

/// How a reply joins the conversation it answers.
struct ReplyThreading {
    parent_message_id: Option<String>,
    references: Option<Vec<String>>,
    provider_thread_id: Option<String>,
}

impl<C> ScheduledMessageSender<ScheduledClaim, SentDelivery> for ScheduledDeliveryAdapter<C>
where
    C: ContactsIngress + ContactListIngress + 'static,
{
    type Prepared = PreparedDelivery;

    async fn prepare(&self, claim: &ScheduledClaim) -> Result<PreparedDelivery, PreparationError> {
        match self
            .prepare_delivery(claim)
            .await
            .map_err(classify_preparation_error)?
        {
            Preparation::Ready(prepared) => Ok(*prepared),
            Preparation::AwaitingParent => Err(PreparationError::AwaitingParent),
        }
    }

    async fn send_prepared(
        &self,
        _: &ScheduledClaim,
        mut prepared: PreparedDelivery,
    ) -> Result<SentDelivery, SubmissionError> {
        let ids = self
            .email_api
            .send_prepared(prepared.provider)
            .await
            .map_err(classify_submission_error)?;
        apply_sent_ids(&mut prepared.delivery.message, ids);
        Ok(prepared.delivery)
    }

    async fn reconcile(&self, claim: &ScheduledClaim) -> anyhow::Result<Option<SentDelivery>> {
        let recorded = claim.delivery.accepted.as_ref().and_then(|accepted| {
            Some(SentIds {
                provider_message_id: accepted.provider_id.clone(),
                provider_thread_id: accepted.provider_thread_id.clone()?,
            })
        });
        let ids = match recorded {
            Some(ids) => {
                tracing::info!(
                    event = "email_send.reconciliation_source",
                    source = "recorded",
                    "provider answer recorded at acceptance adopted without a lookup"
                );
                ids
            }
            None => {
                let Some(header) = claim.delivery.message_id_header.as_deref() else {
                    return Ok(None);
                };
                let Some(ids) = self
                    .email_api
                    .find_sent_message(
                        claim.link.id,
                        header,
                        claim
                            .delivery
                            .submitted_at
                            .map(|submitted| submitted.timestamp()),
                    )
                    .await?
                else {
                    return Ok(None);
                };
                ids
            }
        };
        let (mut message, _) = email_messages_outbound::get::get_message_to_send(
            &self.db,
            claim.delivery.schedule.message_id,
            claim.link.id,
        )
        .await?;
        apply_sent_ids(&mut message, ids);
        // Reconciliation loads cleanup metadata only, never attachment bytes.
        let attachments = email_attachments_outbound::draft::fetch_draft_attachments_by_draft_id(
            &self.db,
            claim.link.id,
            claim.delivery.schedule.message_id,
        )
        .await?;
        Ok(Some(SentDelivery {
            message,
            attachments: Some(attachments),
        }))
    }
}

impl<C> ScheduledDeliveryAdapter<C> {
    #[tracing::instrument(skip_all, fields(
        link_id = %claim.link.id, message_id = %claim.delivery.schedule.message_id,
        claim_id = %claim.delivery.token.0, phase = "load_content",
    ), err)]
    async fn prepare_delivery(&self, claim: &ScheduledClaim) -> anyhow::Result<Preparation> {
        let data = &claim.delivery.schedule;
        let (mut message, sender_contact) =
            content::load_delivery_content(&self.db, &claim.delivery)
                .await
                .context("failed to load scheduled message")?;
        tracing::Span::current().record("phase", "reply_threading");
        let Some(ReplyThreading {
            parent_message_id,
            references,
            provider_thread_id,
        }) = self.reply_threading(claim, &message).await?
        else {
            return Ok(Preparation::AwaitingParent);
        };
        let approved = claim
            .delivery
            .approved_snapshot
            .as_ref()
            .map(|snapshot| serde_json::from_value::<SendSnapshot>(snapshot.clone()))
            .transpose()?
            .as_ref()
            .map(ApprovedAttachments::from)
            .unwrap_or(serde_json::from_value(
                claim.delivery.approved_attachments.clone(),
            )?);
        tracing::Span::current().record("phase", "attachments");
        let started = Instant::now();
        let actor = data
            .actor_id
            .as_deref()
            .and_then(|actor| MacroUserIdStr::parse_from_str(actor).ok());
        self.forwarded_attachments
            .for_delivery(actor.as_ref(), claim.link.id, data.message_id)
            .await?;
        let attachments = prepare_delivery_attachments(
            &self.db,
            &self.s3_client,
            self.attachment_bytes.as_ref(),
            data.actor_id
                .as_deref()
                .unwrap_or_else(|| claim.link.macro_id.as_ref()),
            &self.attachment_bucket,
            &mut message,
            Some(&approved),
        )
        .await?;
        tracing::info!(
            event = "email_send.attachments_prepared",
            duration_ms = started.elapsed().as_millis() as u64,
            "approved email attachments prepared"
        );
        // Only the provider copy carries the pixel; sync brings it back later.
        let mut outgoing = message.clone();
        outgoing.body_html = self
            .read_receipts
            .tracked_html(
                claim.link.id,
                data.message_id,
                outgoing.body_html.as_deref(),
            )
            .await;
        tracing::Span::current().record("phase", "mime_and_credentials");
        let started = Instant::now();
        let request = SendRequest {
            message: outgoing,
            from: sender_contact,
            parent_message_id,
            references,
            message_id: claim.delivery.message_id_header.clone(),
        };
        let provider = self
            .email_api
            .prepare_send(claim.link.id, &request, provider_thread_id.as_deref())
            .await?;
        tracing::info!(
            event = "email_send.mime_prepared",
            duration_ms = started.elapsed().as_millis() as u64,
            "email MIME and provider credentials prepared"
        );
        // The opaque provider request owns MIME, so raw attachment buffers need
        // not be retained while the provider call is in flight.
        message.attachments = None;
        Ok(Preparation::Ready(Box::new(PreparedDelivery {
            provider,
            delivery: SentDelivery {
                message,
                attachments,
            },
        })))
    }

    /// The reply's threading, or `None` while the message it answers is still
    /// being sent from this inbox. Gmail replaces the Message-ID a send
    /// carries, so a parent that was sent but has not synced back yet has its
    /// real one only at Gmail: one read by the id Gmail gave its send.
    async fn reply_threading(
        &self,
        claim: &ScheduledClaim,
        message: &MessageToSend,
    ) -> anyhow::Result<Option<ReplyThreading>> {
        let Some(parent_id) = message.replying_to_id else {
            return Ok(Some(ReplyThreading {
                parent_message_id: None,
                references: None,
                provider_thread_id: message.provider_thread_id.clone(),
            }));
        };
        let parent = email_messages_outbound::scheduled::delivery::reply_parent(
            &self.db,
            claim.link.id,
            parent_id,
        )
        .await?;
        let schedule = parent
            .as_ref()
            .and_then(|parent| parent.schedule.as_ref())
            .map(|schedule| ParentSchedule {
                send_time: schedule.send_time,
                sent: schedule.sent,
                delivery_status: schedule.delivery_status.clone(),
            });
        if waits_for_parent(
            schedule.as_ref(),
            claim.delivery.schedule.send_time,
            Utc::now(),
        ) {
            return Ok(None);
        }
        let (parent_provider_id, parent_thread_id) = parent
            .map(|parent| (parent.provider_id, parent.provider_thread_id))
            .unwrap_or_default();
        let provider_thread_id = message.provider_thread_id.clone().or(parent_thread_id);
        let (parent_message_id, references) =
            generate_email_threading_headers(&self.db, Some(parent_id)).await;
        if parent_message_id.is_some() {
            return Ok(Some(ReplyThreading {
                parent_message_id,
                references,
                provider_thread_id,
            }));
        }
        let Some(parent_provider_id) = parent_provider_id else {
            return Ok(Some(ReplyThreading {
                parent_message_id,
                references,
                provider_thread_id,
            }));
        };
        let fetched = match self
            .email_api
            .get_message(claim.link.id, &parent_provider_id)
            .await
        {
            Ok(fetched) => fetched,
            Err(EmailApiError::NotFound) => None,
            Err(error) => return Err(error.into()),
        };
        let header = |name: &str| {
            fetched
                .as_ref()
                .and_then(|fetched| fetched.message.headers_json.as_ref())
                .and_then(|headers| headers.as_array())
                .and_then(|headers| {
                    headers.iter().find(|header| {
                        header["name"]
                            .as_str()
                            .is_some_and(|header| header.eq_ignore_ascii_case(name))
                    })
                })
                .and_then(|header| header["value"].as_str())
                .map(str::to_owned)
        };
        tracing::info!(
            event = "email_send.parent_headers_fetched",
            found = fetched.is_some(),
            "reply took its parent's threading headers from the provider"
        );
        let (parent_message_id, references) = threading_headers(
            header("Message-ID").map(|id| id.trim_matches(['<', '>']).to_owned()),
            header("References"),
        );
        Ok(Some(ReplyThreading {
            parent_message_id,
            references,
            provider_thread_id,
        }))
    }
}

fn classify_preparation_error(error: anyhow::Error) -> PreparationError {
    if error.is::<AttachmentSnapshotMismatch>()
        || error.is::<PreparedSendContentUnavailable>()
        || error.downcast_ref::<email_core::forwarded_attachments::ForwardedAttachmentError>().is_some_and(|error| matches!(error, email_core::forwarded_attachments::ForwardedAttachmentError::DraftNotFound | email_core::forwarded_attachments::ForwardedAttachmentError::AttachmentNotFound))
        || error.downcast_ref::<EmailApiError>().is_some_and(|error| {
            matches!(
                error,
                EmailApiError::AuthRequired
                    | EmailApiError::Forbidden
                    | EmailApiError::NotFound
                    | EmailApiError::Conflict
                    | EmailApiError::SendRejected { .. }
                    | EmailApiError::ContentTooLarge
                    | EmailApiError::Permanent { .. }
            )
        })
    {
        PreparationError::Failed(error)
    } else {
        PreparationError::Retry(error)
    }
}

fn classify_submission_error(error: EmailApiError) -> SubmissionError {
    // Transport failures, server failures, and malformed success responses
    // cannot establish that Gmail refused delivery.
    match error {
        EmailApiError::AuthRequired
        | EmailApiError::Forbidden
        | EmailApiError::NotFound
        | EmailApiError::Conflict
        | EmailApiError::SendRejected { .. }
        | EmailApiError::RateLimited { .. } => SubmissionError::Rejected(error.into()),
        _ => SubmissionError::Uncertain(error.into()),
    }
}

fn apply_sent_ids(message: &mut MessageToSend, sent_ids: SentIds) {
    message.provider_id = Some(sent_ids.provider_message_id);
    message.provider_thread_id = Some(sent_ids.provider_thread_id);
}

async fn record_sent_contacts<I: ContactsIngress + ContactListIngress>(
    contacts_ingress: &I,
    link: &Link,
    message: &MessageToSend,
) {
    if cfg!(not(feature = "contacts_sync")) {
        return;
    }
    let recipients = email_core::mailbox::inbox_sync::sent_recipient_contacts(
        &link.macro_id,
        link.id,
        message
            .to
            .iter()
            .flatten()
            .chain(message.cc.iter().flatten())
            .chain(message.bcc.iter().flatten())
            .map(|contact| contact.email.as_str()),
    );
    if recipients.is_empty() {
        return;
    }
    let connections = recipients
        .iter()
        .map(|contact| ContactConnection::new(link.macro_id.clone(), contact.clone()))
        .collect();
    let count = recipients.len();
    let _ = contacts_ingress
        .enqueue_contact_connections(connections)
        .await
        .inspect_err(|error| {
            tracing::warn!(
                error = ?error,
                link_id = %link.id,
                count,
                "failed to enqueue sent-mail contact connections"
            );
        });
    let _ = contacts_ingress
        .record_inbox_contacts(inbox_source(link), recipients)
        .await
        .inspect_err(|error| {
            tracing::warn!(
                error = ?error,
                link_id = %link.id,
                "failed to record sent-mail inbox contacts"
            );
        });
}

#[cfg(test)]
mod test;
