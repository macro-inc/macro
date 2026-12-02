use crate::domain::{
    assembler::{message_from_row, split_recipients},
    models::{
        AttachmentDraft, AttachmentForwarded, ContactInfo, EmailErr, EmailThreadMailProjection,
        EmailThreadMetadata, Message, MessageAttachment, MessageLabel, MessageRow, ParsedLabel,
        ParsedMessage, ParsedThread, RecipientType, ScheduledSend, Thread,
        calendar_invitation::CalendarInvitation, mailbox_operation::MessageOperationFacts,
    },
    ports::{EmailRepo, MessagePageRequest, RecipientsByMessageId},
};
use entity_access::domain::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use frecency::domain::ports::FrecencyQueryService;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use uuid::Uuid;

use super::EmailServiceImpl;

mod pages;

/// Most message ids one by-message-id lookup sends in its `= ANY($1)` array.
/// A streamed page asks for up to 4,000 messages; each statement stays short.
pub(super) const MESSAGE_IDS_PER_LOOKUP: usize = 1_000;

/// How many of hydration's six lookups run at once.
#[derive(Clone, Copy)]
pub(super) enum LookupConcurrency {
    /// All six: one message's read, as fast as it goes.
    AllAtOnce,
    /// Two: a batch of pages, which must leave the pool to other requests.
    TwoAtATime,
}

/// What full messages add to their rows, keyed by message id.
pub(super) struct MessageHydration {
    scheduled: HashMap<Uuid, ScheduledSend>,
    attachments: HashMap<Uuid, Vec<MessageAttachment>>,
    draft_attachments: HashMap<Uuid, Vec<AttachmentDraft>>,
    forwarded_attachments: HashMap<Uuid, Vec<AttachmentForwarded>>,
    calendar_invitations: HashMap<Uuid, Vec<CalendarInvitation>>,
    operations: HashMap<Uuid, MessageOperationFacts>,
}

impl MessageHydration {
    /// The full message of `row`. The facts stay, so pages of one batch that
    /// share a message each get it.
    fn message(
        &self,
        row: MessageRow,
        sender: Option<ContactInfo>,
        recipients: Vec<(ContactInfo, RecipientType)>,
        labels: Vec<MessageLabel>,
    ) -> Message {
        let message_id = row.db_id;
        let (to, cc, bcc) = split_recipients(recipients);
        let body_replyless = email_utils::body_replyless::compute_body_replyless(
            row.subject.as_deref(),
            row.body_html_sanitized.as_deref(),
            row.body_text.as_deref(),
        );

        let mut message = message_from_row(
            row,
            sender,
            to,
            cc,
            bcc,
            labels,
            self.attachments
                .get(&message_id)
                .cloned()
                .unwrap_or_default(),
            self.draft_attachments
                .get(&message_id)
                .cloned()
                .unwrap_or_default(),
            self.forwarded_attachments
                .get(&message_id)
                .cloned()
                .unwrap_or_default(),
            self.scheduled.get(&message_id).cloned(),
            body_replyless,
            self.calendar_invitations
                .get(&message_id)
                .cloned()
                .unwrap_or_default(),
        );
        message.operation_status = self.operations.get(&message_id).cloned().map(Into::into);
        message
    }
}

/// Run a by-message-id lookup over `ids` in chunks of
/// [`MESSAGE_IDS_PER_LOOKUP`], one after another, and merge what they found.
/// No ids, no lookup.
async fn by_id_chunks<'ids, Value, Err, Lookup>(
    ids: &'ids [Uuid],
    lookup: impl Fn(&'ids [Uuid]) -> Lookup,
) -> Result<HashMap<Uuid, Value>, EmailErr>
where
    Lookup: Future<Output = Result<HashMap<Uuid, Value>, Err>>,
    anyhow::Error: From<Err>,
{
    let mut found = HashMap::new();
    for chunk in ids.chunks(MESSAGE_IDS_PER_LOOKUP) {
        found.extend(lookup(chunk).await.map_err(anyhow::Error::from)?);
    }
    Ok(found)
}

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: crate::domain::ports::EmailMessageEnqueuer,
    CS: crm::domain::service::CrmService,
    anyhow::Error: From<T::Err>,
{
    /// An entity share grants access to that entity only. Following a retained
    /// thread's alias requires independent access to its entire inbox.
    pub(crate) async fn resolve_thread_read_id_impl(
        &self,
        macro_id: macro_user_id::user_id::MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> Result<Uuid, EmailErr> {
        let inboxes = self
            .email_repo
            .inboxes_for_macro_id(macro_id)
            .await
            .map_err(anyhow::Error::from)?;
        let link_ids: Vec<_> = inboxes.iter().map(|link| link.id).collect();
        Ok(self
            .email_repo
            .redirected_thread_id(thread_id, &link_ids)
            .await
            .map_err(anyhow::Error::from)?
            .unwrap_or(thread_id))
    }

    pub(super) async fn hydrate_full_messages(
        &self,
        message_rows: Vec<MessageRow>,
        mut senders: HashMap<Uuid, ContactInfo>,
        mut recipients: RecipientsByMessageId,
        mut labels: HashMap<Uuid, Vec<MessageLabel>>,
        include_drafts: bool,
    ) -> Result<Vec<Message>, EmailErr> {
        let message_rows: Vec<MessageRow> = message_rows
            .into_iter()
            .filter(|row| include_drafts || !row.is_draft)
            .collect();
        let row_refs: Vec<&MessageRow> = message_rows.iter().collect();
        let hydration = self
            .load_message_hydration(&row_refs, LookupConcurrency::AllAtOnce)
            .await?;

        Ok(message_rows
            .into_iter()
            .map(|row| {
                let sender = senders.remove(&row.db_id);
                let recipient_list = recipients.remove(&row.db_id).unwrap_or_default();
                let message_labels = labels.remove(&row.db_id).unwrap_or_default();
                hydration.message(row, sender, recipient_list, message_labels)
            })
            .collect())
    }

    /// Read what full messages add to `message_rows`.
    pub(super) async fn load_message_hydration(
        &self,
        message_rows: &[&MessageRow],
        concurrency: LookupConcurrency,
    ) -> Result<MessageHydration, EmailErr> {
        let message_ids: Vec<Uuid> = message_rows.iter().map(|row| row.db_id).collect();
        let message_ids_with_attachments: Vec<Uuid> = message_rows
            .iter()
            .filter(|message| message.has_attachments)
            .map(|message| message.db_id)
            .collect();
        let draft_message_ids: Vec<Uuid> = message_rows
            .iter()
            .filter(|message| !message.is_sent)
            .map(|message| message.db_id)
            .collect();

        let scheduled = by_id_chunks(&message_ids, |ids| {
            self.email_repo.scheduled_sends_by_message_ids(ids)
        });
        let attachments = by_id_chunks(&message_ids_with_attachments, |ids| {
            self.email_repo.attachments_by_message_ids(ids)
        });
        let draft_attachments = by_id_chunks(&draft_message_ids, |ids| {
            self.email_repo.draft_attachments_by_message_ids(ids)
        });
        let forwarded_attachments = by_id_chunks(&draft_message_ids, |ids| {
            self.email_repo.forwarded_attachments_by_message_ids(ids)
        });
        let calendar_invitations = by_id_chunks(&message_ids, |ids| {
            self.email_repo.calendar_invitations_by_message_ids(ids)
        });
        let operations = by_id_chunks(&message_ids, |ids| {
            self.email_repo.message_operation_facts(ids)
        });

        let (
            scheduled,
            attachments,
            draft_attachments,
            forwarded_attachments,
            calendar_invitations,
            operations,
        ) = match concurrency {
            LookupConcurrency::AllAtOnce => tokio::try_join!(
                scheduled,
                attachments,
                draft_attachments,
                forwarded_attachments,
                calendar_invitations,
                operations,
            )?,
            LookupConcurrency::TwoAtATime => {
                let (scheduled, attachments) = tokio::try_join!(scheduled, attachments)?;
                let (draft_attachments, forwarded_attachments) =
                    tokio::try_join!(draft_attachments, forwarded_attachments)?;
                let (calendar_invitations, operations) =
                    tokio::try_join!(calendar_invitations, operations)?;
                (
                    scheduled,
                    attachments,
                    draft_attachments,
                    forwarded_attachments,
                    calendar_invitations,
                    operations,
                )
            }
        };

        Ok(MessageHydration {
            scheduled,
            attachments,
            draft_attachments,
            forwarded_attachments,
            calendar_invitations,
            operations,
        })
    }

    #[tracing::instrument(err, skip(self, receipt))]
    pub(crate) async fn get_thread_with_messages_impl(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<Thread>, EmailErr> {
        let request = MessagePageRequest {
            receipt,
            offset,
            limit,
        };
        super::single_page(self.thread_pages_full(vec![request]).await)
    }

    #[tracing::instrument(err, skip(self, receipt))]
    pub(crate) async fn get_thread_parsed_impl(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<ParsedThread>, EmailErr> {
        let reader = label_reader(&receipt).cloned();
        let request = MessagePageRequest {
            receipt,
            offset,
            limit,
        };
        let Some(page) = super::single_page(self.thread_pages_parsed(vec![request]).await)? else {
            return Ok(None);
        };

        // Thread labels are the distinct set across ALL the thread's messages,
        // independent of the fetched message page (unlike per-message labels).
        let labels = self
            .email_repo
            .labels_by_thread_ids(&[page.row.db_id], reader.as_ref())
            .await
            .map_err(anyhow::Error::from)?
            .into_iter()
            .map(|l| ParsedLabel {
                id: Some(l.id),
                provider_id: l.provider_label_id,
                name: l.name,
            })
            .collect();

        Ok(Some(ParsedThread {
            row: page.row,
            messages: page.messages,
            labels,
        }))
    }

    /// Fetch canonical metadata for authorized email threads in one repository batch.
    pub(crate) async fn get_email_thread_metadata_impl(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, EmailThreadMetadata>, EmailErr> {
        let thread_ids = email_thread_ids_from_receipts(receipts)?;

        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }

        Ok(self
            .email_repo
            .thread_metadata_by_ids(&thread_ids)
            .await
            .map_err(anyhow::Error::from)?
            .into_iter()
            .map(|metadata| (metadata.thread_id, metadata))
            .collect())
    }

    /// Fetch Mail projection data for authorized threads in one repository batch.
    pub(crate) async fn get_email_thread_mail_projections_impl(
        &self,
        viewer: macro_user_id::user_id::MacroUserIdStr<'static>,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, EmailThreadMailProjection>, EmailErr> {
        let thread_ids = email_thread_ids_from_receipts(receipts)?;

        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }

        Ok(self
            .email_repo
            .thread_mail_projections_by_ids(viewer, &thread_ids)
            .await
            .map_err(anyhow::Error::from)?
            .into_iter()
            .map(|projection| (projection.thread_id, projection))
            .collect())
    }

    /// Fetch the newest non-draft content message for each authorized thread in one
    /// repository batch, then assemble senders, recipients, and labels in bulk.
    pub(crate) async fn get_latest_messages_parsed_impl(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, ParsedMessage>, EmailErr> {
        let reader = batch_label_reader(&receipts);
        let thread_ids = email_thread_ids_from_receipts(receipts)?;

        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = self
            .email_repo
            .latest_content_message_rows(&thread_ids)
            .await
            .map_err(anyhow::Error::from)?;
        let message_ids = rows.iter().map(|row| row.db_id).collect::<Vec<_>>();
        let (mut senders, mut recipients, mut labels) = tokio::try_join!(
            async {
                self.email_repo
                    .senders_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .recipients_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .labels_by_message_ids(&message_ids, reader.as_ref())
                    .await
                    .map_err(anyhow::Error::from)
            },
        )?;

        Ok(rows
            .into_iter()
            .map(|row| {
                let message_id = row.db_id;
                let thread_id = row.thread_db_id;
                let message = parsed_message_from_row(
                    row,
                    senders.remove(&message_id),
                    recipients.remove(&message_id).unwrap_or_default(),
                    labels.remove(&message_id).unwrap_or_default(),
                );
                (thread_id, message)
            })
            .collect())
    }

    /// Fetch and fully hydrate the newest non-draft content message for each
    /// authorized thread.
    pub(crate) async fn get_latest_messages_full_impl(
        &self,
        receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> Result<HashMap<Uuid, Message>, EmailErr> {
        let reader = batch_label_reader(&receipts);
        let thread_ids = email_thread_ids_from_receipts(receipts)?;

        if thread_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let rows = self
            .email_repo
            .latest_content_message_rows(&thread_ids)
            .await
            .map_err(anyhow::Error::from)?;
        let message_ids = rows.iter().map(|row| row.db_id).collect::<Vec<_>>();
        let (senders, recipients, labels) = tokio::try_join!(
            async {
                self.email_repo
                    .senders_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .recipients_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .labels_by_message_ids(&message_ids, reader.as_ref())
                    .await
                    .map_err(anyhow::Error::from)
            },
        )?;

        Ok(self
            .hydrate_full_messages(rows, senders, recipients, labels, true)
            .await?
            .into_iter()
            .map(|message| (message.thread_db_id, message))
            .collect())
    }
}

/// Who the labels of a receipt's thread are read for.
fn label_reader(
    receipt: &EntityAccessReceipt<ViewAccessLevel>,
) -> Option<&MacroUserIdStr<'static>> {
    receipt.get_authenticated_user().ok()
}

/// Who a batch's labels are read for: the one person who holds every receipt,
/// or no one when the receipts are not all the same person's.
fn batch_label_reader(
    receipts: &[EntityAccessReceipt<ViewAccessLevel>],
) -> Option<MacroUserIdStr<'static>> {
    let reader = label_reader(receipts.first()?)?;
    receipts
        .iter()
        .all(|receipt| label_reader(receipt) == Some(reader))
        .then(|| reader.clone())
}

pub(super) fn email_thread_ids_from_receipts(
    receipts: Vec<EntityAccessReceipt<ViewAccessLevel>>,
) -> Result<Vec<Uuid>, EmailErr> {
    receipts
        .into_iter()
        .map(|receipt| {
            if receipt.entity().entity_type != EntityType::EmailThread {
                return Err(EmailErr::Unauthorized);
            }
            Uuid::parse_str(&receipt.entity().entity_id)
                .map_err(|err| EmailErr::RepoErr(anyhow::anyhow!("invalid thread id: {err}")))
        })
        .collect()
}

fn parsed_message_from_row(
    row: MessageRow,
    sender: Option<ContactInfo>,
    recipients: Vec<(ContactInfo, crate::domain::models::RecipientType)>,
    labels: Vec<MessageLabel>,
) -> ParsedMessage {
    let (to, cc, bcc) = split_recipients(recipients);
    let body_replyless = email_utils::body_replyless::compute_body_replyless(
        row.subject.as_deref(),
        row.body_html_sanitized.as_deref(),
        row.body_text.as_deref(),
    );
    let body_parsed = email_utils::body_parsed::compute_body_parsed(
        row.body_html_sanitized.is_some(),
        &body_replyless,
    );

    ParsedMessage {
        draft_generation: row.draft_generation,
        db_id: row.db_id,
        link_id: row.link_id,
        thread_db_id: row.thread_db_id,
        subject: row.subject,
        snippet: row.snippet,
        from: sender,
        to,
        cc,
        bcc,
        labels: labels
            .into_iter()
            .map(|label| ParsedLabel {
                id: label.id,
                provider_id: label.provider_label_id,
                name: label.name.unwrap_or_default(),
            })
            .collect(),
        body_parsed,
        body_text: row.body_text,
        body_html_sanitized: row.body_html_sanitized,
        body_macro: row.body_macro,
        body_replyless,
        internal_date_ts: row.internal_date_ts,
        sent_at: row.sent_at,
        is_read: row.is_read,
        is_starred: row.is_starred,
        is_sent: row.is_sent,
        is_draft: row.is_draft,
        has_attachments: row.has_attachments,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

#[cfg(test)]
mod test;
