use crate::{
    assembler::{message_from_row, split_recipients, thread_from_row},
    models::{
        ContactInfo, EmailErr, EmailThreadMailProjection, EmailThreadMetadata, Message,
        MessageLabel, MessageRow, ParsedLabel, ParsedMessage, ParsedThread, Thread, ThreadRow,
    },
    ports::{EmailRepo, RecipientsByMessageId},
};
use entity_access_core::models::{
    AccessLevel, EntityAccessReceipt, EntityPermission, EntityType, ViewAccessLevel,
};
use frecency_core::ports::FrecencyQueryService;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use uuid::Uuid;

use super::EmailServiceImpl;

/// The thread page and its sub-resources, scoped to the viewer.
struct ThreadFetchResult {
    thread_row: ThreadRow,
    message_rows: Vec<MessageRow>,
    senders: HashMap<Uuid, ContactInfo>,
    recipients: RecipientsByMessageId,
    labels: HashMap<Uuid, Vec<MessageLabel>>,
}

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: crate::ports::EmailMessageEnqueuer,
    CS: crm_core::service::CrmService,
    anyhow::Error: From<T::Err>,
{
    test_visible! {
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
    }

    /// Fetch thread row, paginated messages, and their core sub-resources
    /// (senders, recipients, labels). Returns `None` if the thread doesn't exist.
    async fn fetch_thread_core(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<ThreadFetchResult>, EmailErr> {
        let requested_id = Uuid::parse_str(&receipt.entity().entity_id)
            .map_err(|e| EmailErr::RepoErr(anyhow::anyhow!("invalid thread id: {}", e)))?;
        let thread_id = match receipt.get_authenticated_user() {
            Ok(actor) => {
                self.resolve_thread_read_id_impl(actor.clone(), requested_id)
                    .await?
            }
            Err(_) => requested_id,
        };

        let thread_row = self
            .email_repo
            .thread_by_id(thread_id)
            .await
            .map_err(anyhow::Error::from)?;

        let Some(thread_row) = thread_row else {
            return Ok(None);
        };

        let mut message_rows = self
            .email_repo
            .messages_by_thread_id_paginated(thread_id, offset, limit)
            .await
            .map_err(anyhow::Error::from)?;

        let is_owner = thread_id != requested_id
            || matches!(
                receipt.entity_permission(),
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Owner
                }
            );
        if !is_owner {
            message_rows.retain(|row| !row.is_draft);
        }

        let mut message_ids: Vec<Uuid> = message_rows.iter().map(|m| m.db_id).collect();

        if message_ids.is_empty() {
            return Ok(Some(ThreadFetchResult {
                thread_row,
                message_rows: vec![],
                senders: HashMap::new(),
                recipients: HashMap::new(),
                labels: HashMap::new(),
            }));
        }

        // A reply in another inbox can reopen here when the viewer can edit
        // the conversation and the reply belongs to an inbox in their Drafts.
        if (is_owner
            || receipt
                .entity_permission()
                .allows_access_level(AccessLevel::Edit))
            && let Ok(macro_id) = receipt.get_authenticated_user()
        {
            let accessible = self
                .email_repo
                .inboxes_for_macro_id(macro_id.clone())
                .await
                .map_err(anyhow::Error::from)?;
            let link_ids: Vec<Uuid> = accessible.iter().map(|l| l.id).collect();
            let reply_drafts = self
                .email_repo
                .cross_inbox_reply_drafts(&message_ids, &link_ids, thread_id)
                .await
                .map_err(anyhow::Error::from)?;
            for draft in reply_drafts {
                message_ids.push(draft.db_id);
                message_rows.push(draft);
            }
        }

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
                    .labels_by_message_ids(&message_ids, label_reader(receipt))
                    .await
                    .map_err(anyhow::Error::from)
            },
        )?;

        Ok(Some(ThreadFetchResult {
            thread_row,
            message_rows,
            senders,
            recipients,
            labels,
        }))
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

        let (
            mut scheduled,
            mut attachments,
            mut draft_attachments,
            mut forwarded_attachments,
            mut calendar_invitations,
            mut operations,
        ) = tokio::try_join!(
            async {
                self.email_repo
                    .scheduled_sends_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .attachments_by_message_ids(&message_ids_with_attachments)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .draft_attachments_by_message_ids(&draft_message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .forwarded_attachments_by_message_ids(&draft_message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .calendar_invitations_by_message_ids(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
            async {
                self.email_repo
                    .message_operation_facts(&message_ids)
                    .await
                    .map_err(anyhow::Error::from)
            },
        )?;

        Ok(message_rows
            .into_iter()
            .map(|row| {
                let operation_status = operations.remove(&row.db_id).map(Into::into);
                let sender = senders.remove(&row.db_id);
                let recipient_list = recipients.remove(&row.db_id).unwrap_or_default();
                let scheduled_send_time = scheduled.remove(&row.db_id);
                let message_labels = labels.remove(&row.db_id).unwrap_or_default();
                let message_attachments = attachments.remove(&row.db_id).unwrap_or_default();
                let message_draft_attachments =
                    draft_attachments.remove(&row.db_id).unwrap_or_default();
                let message_forwarded_attachments =
                    forwarded_attachments.remove(&row.db_id).unwrap_or_default();
                let message_calendar_invitations =
                    calendar_invitations.remove(&row.db_id).unwrap_or_default();

                let (to, cc, bcc) = split_recipients(recipient_list);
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
                    message_labels,
                    message_attachments,
                    message_draft_attachments,
                    message_forwarded_attachments,
                    scheduled_send_time,
                    body_replyless,
                    message_calendar_invitations,
                );
                message.operation_status = operation_status;
                message
            })
            .collect())
    }

    test_visible! {
    #[tracing::instrument(err, skip(self, receipt))]
    pub(crate) async fn get_thread_with_messages_impl(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<Thread>, EmailErr> {
        let Some(ThreadFetchResult {
            thread_row,
            message_rows,
            senders,
            recipients,
            labels,
        }) = self.fetch_thread_core(&receipt, offset, limit).await?
        else {
            return Ok(None);
        };

        // Draft visibility was decided before collecting the page's rows.
        let messages = self
            .hydrate_full_messages(message_rows, senders, recipients, labels, true)
            .await?;

        Ok(Some(thread_from_row(thread_row, messages)))
    }
    }

    test_visible! {
    #[tracing::instrument(err, skip(self, receipt))]
    pub(crate) async fn get_thread_parsed_impl(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<ParsedThread>, EmailErr> {
        let Some(ThreadFetchResult {
            thread_row,
            message_rows,
            mut senders,
            mut recipients,
            mut labels,
        }) = self.fetch_thread_core(&receipt, offset, limit).await?
        else {
            return Ok(None);
        };

        let messages: Vec<ParsedMessage> = message_rows
            .into_iter()
            .map(|row| {
                let message_id = row.db_id;
                parsed_message_from_row(
                    row,
                    senders.remove(&message_id),
                    recipients.remove(&message_id).unwrap_or_default(),
                    labels.remove(&message_id).unwrap_or_default(),
                )
            })
            .collect();

        // Thread labels are the distinct set across ALL the thread's messages,
        // independent of the fetched message page (unlike per-message labels).
        let labels = self
            .email_repo
            .labels_by_thread_ids(&[thread_row.db_id], label_reader(&receipt))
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
            row: thread_row,
            messages,
            labels,
        }))
    }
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

    test_visible! {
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
    }

    test_visible! {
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
    recipients: Vec<(ContactInfo, crate::models::RecipientType)>,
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
