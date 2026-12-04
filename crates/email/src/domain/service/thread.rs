use crate::domain::{
    assembler::{message_from_row, split_recipients, thread_from_row},
    models::{
        ContactInfo, EmailErr, EmailThreadMailProjection, EmailThreadMetadata, Message,
        MessageLabel, MessageRow, ParsedLabel, ParsedMessage, ParsedThread, ReplyParent, Thread,
        ThreadMessagePage, ThreadRow,
    },
    ports::{EmailRepo, MessagePageRequest, RecipientsByMessageId},
};
use entity_access::domain::models::{
    AccessLevel, EntityAccessReceipt, EntityPermission, EntityType, ViewAccessLevel,
};
use frecency::domain::ports::FrecencyQueryService;
use futures::{StreamExt, TryStreamExt};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{HashMap, HashSet, hash_map::Entry};
use uuid::Uuid;

use super::EmailServiceImpl;

/// Most pages one message query reads. A page sorts all of its thread's
/// messages, so a batch's pages are split: one huge or cold thread then slows
/// and can time out only its own chunk, and the chunks' reads overlap.
const PAGES_PER_QUERY: usize = 25;

/// Most message ids one sub-resource query (senders, recipients, labels)
/// reads, for the same reason: each id is a few random index reads.
const MESSAGES_PER_QUERY: usize = 1_000;

/// Most chunk queries of one resource in flight at once, per batch.
const CHUNK_CONCURRENCY: usize = 4;

/// Run repository queries, at most [`CHUNK_CONCURRENCY`] at a time.
/// Results are in completion order.
async fn in_chunks<R, E>(
    queries: Vec<impl Future<Output = Result<R, E>>>,
) -> Result<Vec<R>, EmailErr>
where
    anyhow::Error: From<E>,
{
    futures::stream::iter(queries)
        .buffer_unordered(CHUNK_CONCURRENCY)
        .try_collect()
        .await
        .map_err(repo_err)
}

/// A repository error as the service reports it.
fn repo_err<E>(error: E) -> EmailErr
where
    anyhow::Error: From<E>,
{
    EmailErr::RepoErr(anyhow::Error::from(error))
}

/// Pages of threads one actor asked for, and the sub-resources of every
/// message on them.
struct ThreadPages {
    /// One entry per request, in request order: the thread and its page's
    /// rows, or `None` when the thread does not exist.
    pages: Vec<Option<(ThreadRow, Vec<MessageRow>)>>,
    senders: HashMap<Uuid, ContactInfo>,
    recipients: RecipientsByMessageId,
    labels: HashMap<Uuid, Vec<MessageLabel>>,
}

/// One actor's pages, with every distinct message row on them once.
struct PageBatch {
    /// The index in the caller's requests of each page.
    requests: Vec<usize>,
    /// Each page's message ids in order, or `None` when its thread does not exist.
    page_ids: Vec<Option<Vec<Uuid>>>,
    /// Every distinct row on the pages.
    rows: Vec<MessageRow>,
    /// The rows' sub-resources; its own `pages` are moved out into the fields above.
    pages: ThreadPages,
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
        let link_ids = self.inbox_ids_for(macro_id).await?;
        Ok(self
            .redirected_thread_ids(&[thread_id], &link_ids)
            .await?
            .remove(&thread_id)
            .unwrap_or(thread_id))
    }

    /// The ids of every inbox `macro_id` reaches.
    async fn inbox_ids_for(&self, macro_id: MacroUserIdStr<'_>) -> Result<Vec<Uuid>, EmailErr> {
        Ok(self
            .email_repo
            .inboxes_for_macro_id(macro_id)
            .await
            .map_err(anyhow::Error::from)?
            .iter()
            .map(|link| link.id)
            .collect())
    }

    /// The canonical thread of each of `thread_ids` that redirects within
    /// `link_ids`; see [`EmailRepo::redirected_thread_ids`].
    async fn redirected_thread_ids(
        &self,
        thread_ids: &[Uuid],
        link_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, EmailErr> {
        if thread_ids.is_empty() || link_ids.is_empty() {
            return Ok(HashMap::new());
        }
        Ok(self
            .email_repo
            .redirected_thread_ids(thread_ids, link_ids)
            .await
            .map_err(anyhow::Error::from)?)
    }

    /// Fetch each requested thread's row and page of messages, and the core
    /// sub-resources (senders, recipients, labels) of every message on them,
    /// in one query per resource for all the pages. `actor` is who holds every
    /// receipt: their inboxes decide redirects and cross-inbox reply drafts,
    /// and their labels are the ones read.
    #[tracing::instrument(
        err,
        skip_all,
        fields(pages = requests.len(), messages = tracing::field::Empty)
    )]
    async fn fetch_thread_pages(
        &self,
        actor: Option<&MacroUserIdStr<'static>>,
        requests: &[&MessagePageRequest],
    ) -> Result<ThreadPages, EmailErr> {
        let requested_ids = requests
            .iter()
            .map(|request| receipt_thread_id(&request.receipt))
            .collect::<Result<Vec<_>, _>>()?;

        let link_ids = match actor {
            Some(actor) => self.inbox_ids_for(actor.clone()).await?,
            None => Vec::new(),
        };
        let redirects = self
            .redirected_thread_ids(&distinct(requested_ids.iter().copied()), &link_ids)
            .await?;
        let thread_ids: Vec<Uuid> = requested_ids
            .iter()
            .map(|id| redirects.get(id).copied().unwrap_or(*id))
            .collect();

        let threads: HashMap<Uuid, ThreadRow> = self
            .email_repo
            .threads_by_ids(&distinct(thread_ids.iter().copied()))
            .await
            .map_err(anyhow::Error::from)?
            .into_iter()
            .map(|thread| (thread.db_id, thread))
            .collect();

        // A thread may appear once per page query, so a thread asked for twice
        // (two pages of it, or two ids that redirect to it) is read in a later
        // round. Most calls take one.
        let mut rows: Vec<Vec<MessageRow>> = vec![Vec::new(); requests.len()];
        let mut pending: Vec<usize> = (0..requests.len())
            .filter(|&index| threads.contains_key(&thread_ids[index]))
            .collect();
        while !pending.is_empty() {
            let mut seen = HashSet::new();
            let (round, later): (Vec<usize>, Vec<usize>) = pending
                .into_iter()
                .partition(|&index| seen.insert(thread_ids[index]));
            let pages: Vec<ThreadMessagePage> = round
                .iter()
                .map(|&index| ThreadMessagePage {
                    thread_id: thread_ids[index],
                    offset: requests[index].offset,
                    limit: requests[index].limit,
                })
                .collect();
            let request_of: HashMap<Uuid, usize> = round
                .iter()
                .map(|&index| (thread_ids[index], index))
                .collect();
            let chunks = in_chunks(
                pages
                    .chunks(PAGES_PER_QUERY)
                    .map(|chunk| self.email_repo.messages_by_thread_pages(chunk))
                    .collect(),
            )
            .await?;
            for row in chunks.into_iter().flatten() {
                if let Some(&index) = request_of.get(&row.thread_db_id) {
                    rows[index].push(row);
                }
            }
            pending = later;
        }

        let mut parents = Vec::new();
        let mut parent_requests: HashMap<Uuid, Vec<usize>> = HashMap::new();
        for (index, request) in requests.iter().enumerate() {
            let permission = request.receipt.entity_permission();
            let is_owner = thread_ids[index] != requested_ids[index]
                || matches!(
                    permission,
                    EntityPermission::AccessLevel {
                        access_level: AccessLevel::Owner
                    }
                );
            if !is_owner {
                rows[index].retain(|row| !row.is_draft);
            }

            // A reply in another inbox can reopen here when the viewer can edit
            // the conversation and the reply belongs to an inbox in their Drafts.
            if actor.is_none() || !(is_owner || permission.allows_access_level(AccessLevel::Edit)) {
                continue;
            }
            for row in &rows[index] {
                match parent_requests.entry(row.db_id) {
                    Entry::Occupied(mut entry) => entry.get_mut().push(index),
                    Entry::Vacant(entry) => {
                        entry.insert(vec![index]);
                        parents.push(ReplyParent {
                            message_id: row.db_id,
                            thread_id: thread_ids[index],
                        });
                    }
                }
            }
        }
        if !parents.is_empty() && !link_ids.is_empty() {
            for draft in self
                .email_repo
                .cross_inbox_reply_drafts(&parents, &link_ids)
                .await
                .map_err(anyhow::Error::from)?
            {
                let Some((&last, rest)) = draft
                    .replying_to_id
                    .and_then(|parent| parent_requests.get(&parent))
                    .and_then(|requests| requests.split_last())
                else {
                    continue;
                };
                for &index in rest {
                    rows[index].push(draft.clone());
                }
                rows[last].push(draft);
            }
        }

        let message_ids = distinct(rows.iter().flatten().map(|row| row.db_id));
        tracing::Span::current().record("messages", message_ids.len() as i64);
        let (senders, recipients, labels) = if message_ids.is_empty() {
            Default::default()
        } else {
            let (senders, recipients, labels) = tokio::try_join!(
                in_chunks(
                    message_ids
                        .chunks(MESSAGES_PER_QUERY)
                        .map(|chunk| self.email_repo.senders_by_message_ids(chunk))
                        .collect(),
                ),
                in_chunks(
                    message_ids
                        .chunks(MESSAGES_PER_QUERY)
                        .map(|chunk| self.email_repo.recipients_by_message_ids(chunk))
                        .collect(),
                ),
                in_chunks(
                    message_ids
                        .chunks(MESSAGES_PER_QUERY)
                        .map(|chunk| self.email_repo.labels_by_message_ids(chunk, actor))
                        .collect(),
                ),
            )?;
            // Chunks hold disjoint ids, so their maps merge without collisions.
            (
                senders.into_iter().flatten().collect(),
                recipients.into_iter().flatten().collect(),
                labels.into_iter().flatten().collect(),
            )
        };

        let pages = thread_ids
            .iter()
            .zip(rows)
            .map(|(thread_id, rows)| threads.get(thread_id).cloned().map(|thread| (thread, rows)))
            .collect();
        Ok(ThreadPages {
            pages,
            senders,
            recipients,
            labels,
        })
    }

    /// Fetch every request's page, one batch per actor (normally one).
    async fn message_page_batches(
        &self,
        requests: &[MessagePageRequest],
    ) -> Result<Vec<PageBatch>, EmailErr> {
        let mut actors: Vec<(Option<&MacroUserIdStr<'static>>, Vec<usize>)> = Vec::new();
        for (index, request) in requests.iter().enumerate() {
            let actor = request.receipt.get_authenticated_user().ok();
            match actors.iter_mut().find(|(known, _)| *known == actor) {
                Some((_, indices)) => indices.push(index),
                None => actors.push((actor, vec![index])),
            }
        }

        let mut batches = Vec::with_capacity(actors.len());
        for (actor, requests_in_batch) in actors {
            let batch: Vec<&MessagePageRequest> = requests_in_batch
                .iter()
                .map(|&index| &requests[index])
                .collect();
            let mut pages = self.fetch_thread_pages(actor, &batch).await?;

            // Pages can share a message (two overlapping pages of one thread):
            // keep its row once, and copy the built message into each page.
            let mut page_ids = Vec::with_capacity(batch.len());
            let mut rows = Vec::new();
            let mut seen = HashSet::new();
            for page in std::mem::take(&mut pages.pages) {
                page_ids.push(page.map(|(_, page_rows)| {
                    page_rows
                        .into_iter()
                        .map(|row| {
                            let id = row.db_id;
                            if seen.insert(id) {
                                rows.push(row);
                            }
                            id
                        })
                        .collect()
                }));
            }
            batches.push(PageBatch {
                requests: requests_in_batch,
                page_ids,
                rows,
                pages,
            });
        }
        Ok(batches)
    }

    /// Fetch a page of parsed messages for each request; see
    /// [`crate::domain::ports::EmailContentService::get_message_pages_parsed`].
    pub(crate) async fn get_message_pages_parsed_impl(
        &self,
        requests: Vec<MessagePageRequest>,
    ) -> Result<Vec<Option<Vec<ParsedMessage>>>, EmailErr> {
        let mut results = (0..requests.len()).map(|_| None).collect::<Vec<_>>();
        for batch in self.message_page_batches(&requests).await? {
            let messages = parse_messages(batch.rows, batch.pages);
            place(
                &mut results,
                batch.requests,
                batch.page_ids,
                messages,
                |message| message.db_id,
            );
        }
        Ok(results)
    }

    /// Fetch a page of fully hydrated messages for each request; see
    /// [`crate::domain::ports::EmailContentService::get_message_pages_full`].
    pub(crate) async fn get_message_pages_full_impl(
        &self,
        requests: Vec<MessagePageRequest>,
    ) -> Result<Vec<Option<Vec<Message>>>, EmailErr> {
        let mut results = (0..requests.len()).map(|_| None).collect::<Vec<_>>();
        for batch in self.message_page_batches(&requests).await? {
            let ThreadPages {
                senders,
                recipients,
                labels,
                ..
            } = batch.pages;
            // Draft visibility was decided before collecting the pages' rows.
            let messages = self
                .hydrate_full_messages(batch.rows, senders, recipients, labels, true)
                .await?;
            place(
                &mut results,
                batch.requests,
                batch.page_ids,
                messages,
                |message| message.db_id,
            );
        }
        Ok(results)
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
        let actor = request.receipt.get_authenticated_user().ok();
        let mut pages = self.fetch_thread_pages(actor, &[&request]).await?;
        let Some((thread_row, rows)) = pages.pages.pop().flatten() else {
            return Ok(None);
        };

        // Draft visibility was decided before collecting the page's rows.
        let messages = self
            .hydrate_full_messages(rows, pages.senders, pages.recipients, pages.labels, true)
            .await?;

        Ok(Some(thread_from_row(thread_row, messages)))
    }

    #[tracing::instrument(err, skip(self, receipt))]
    pub(crate) async fn get_thread_parsed_impl(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        offset: i64,
        limit: i64,
    ) -> Result<Option<ParsedThread>, EmailErr> {
        let request = MessagePageRequest {
            receipt,
            offset,
            limit,
        };
        let actor = request.receipt.get_authenticated_user().ok();
        let mut pages = self.fetch_thread_pages(actor, &[&request]).await?;
        let Some((thread_row, rows)) = pages.pages.pop().flatten() else {
            return Ok(None);
        };
        let messages = parse_messages(rows, pages);

        // Thread labels are the distinct set across ALL the thread's messages,
        // independent of the fetched message page (unlike per-message labels).
        let labels = self
            .email_repo
            .labels_by_thread_ids(&[thread_row.db_id], label_reader(&request.receipt))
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

/// The thread a receipt names.
fn receipt_thread_id(receipt: &EntityAccessReceipt<ViewAccessLevel>) -> Result<Uuid, EmailErr> {
    Uuid::parse_str(&receipt.entity().entity_id)
        .map_err(|e| EmailErr::RepoErr(anyhow::anyhow!("invalid thread id: {}", e)))
}

/// `ids` without repeats, in first-seen order.
fn distinct(ids: impl IntoIterator<Item = Uuid>) -> Vec<Uuid> {
    let mut seen = HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// Parse distinct rows with the sub-resources fetched for them.
fn parse_messages(rows: Vec<MessageRow>, mut pages: ThreadPages) -> Vec<ParsedMessage> {
    rows.into_iter()
        .map(|row| {
            let message_id = row.db_id;
            parsed_message_from_row(
                row,
                pages.senders.remove(&message_id),
                pages.recipients.remove(&message_id).unwrap_or_default(),
                pages.labels.remove(&message_id).unwrap_or_default(),
            )
        })
        .collect()
}

/// Put messages built once per distinct row back into the pages that listed
/// them, in each page's order, at their requests' places in `results`. A
/// message is copied only when another page still needs it.
fn place<M: Clone>(
    results: &mut [Option<Vec<M>>],
    requests: Vec<usize>,
    page_ids: Vec<Option<Vec<Uuid>>>,
    messages: Vec<M>,
    id_of: impl Fn(&M) -> Uuid,
) {
    let mut built: HashMap<Uuid, M> = messages
        .into_iter()
        .map(|message| (id_of(&message), message))
        .collect();
    let mut uses: HashMap<Uuid, usize> = HashMap::new();
    for id in page_ids.iter().flatten().flatten() {
        *uses.entry(*id).or_default() += 1;
    }
    for (request, ids) in requests.into_iter().zip(page_ids) {
        results[request] = ids.map(|ids| {
            ids.into_iter()
                .filter_map(|id| {
                    let left = uses.get_mut(&id)?;
                    *left -= 1;
                    if *left == 0 {
                        built.remove(&id)
                    } else {
                        built.get(&id).cloned()
                    }
                })
                .collect()
        });
    }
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
