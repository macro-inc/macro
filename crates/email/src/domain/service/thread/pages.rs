//! Many threads' message pages read as one batch.
//!
//! What only one thread decides stays per thread: its row, its page of
//! messages, which drafts the viewer sees and the reply drafts other inboxes
//! hold. Everything looked up by message id runs once per group of pages
//! (up to 1,000 messages), one or two lookups at a time, so a backfill page
//! holds a few pool connections however many threads it asks for. A group
//! whose lookup fails is read again page by page, so one bad row fails only
//! its own thread.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use entity_access::domain::models::{AccessLevel, EntityPermission};
use frecency::domain::ports::FrecencyQueryService;
use futures::{StreamExt as _, stream};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::{
    EmailServiceImpl, LookupConcurrency, MESSAGE_IDS_PER_LOOKUP, MessageHydration, by_id_chunks,
    label_reader, parsed_message_from_row,
};
use crate::domain::{
    models::{
        ContactInfo, EmailErr, MessageLabel, MessageRow, ParsedMessage, RecipientType, Thread,
        ThreadRow,
    },
    ports::{EmailRepo, MessagePageRequest, RecipientsByMessageId, ThreadPageLoad},
};

/// Most threads whose own rows one batch reads at a time. Each runs its
/// queries one after another, so this is also the most connections a batch
/// holds.
const CONCURRENT_THREAD_READS: usize = 4;

/// Who reads a page's labels: the signed-in viewer, or no one (system labels
/// alone).
type LabelReader = Option<MacroUserIdStr<'static>>;

/// Each message's labels as one reader sees them.
type LabelsByMessage = HashMap<Uuid, Vec<MessageLabel>>;

/// One thread's page after its own reads, before the shared lookups.
struct ThreadPage {
    thread_row: ThreadRow,
    /// In page order, with the viewer's reply drafts from other inboxes last.
    message_rows: Vec<MessageRow>,
    reader: LabelReader,
}

/// A page of parsed messages with its thread row.
pub(crate) struct ParsedPage {
    pub(crate) row: ThreadRow,
    pub(crate) messages: Vec<ParsedMessage>,
}

/// What a group of pages' messages share, keyed by message id. Labels depend
/// on who reads them, so each reader has its own lookup.
struct SharedFacts {
    senders: HashMap<Uuid, ContactInfo>,
    recipients: RecipientsByMessageId,
    labels: HashMap<LabelReader, LabelsByMessage>,
    /// What full messages add; `None` for parsed pages.
    hydration: Option<MessageHydration>,
}

/// A message's sender, recipients and labels.
type MessageFacts = (
    Option<ContactInfo>,
    Vec<(ContactInfo, RecipientType)>,
    Vec<MessageLabel>,
);

impl SharedFacts {
    /// The sender, recipients and labels of `message_id` as `reader` sees
    /// them.
    fn of(&self, reader: &LabelReader, message_id: Uuid) -> MessageFacts {
        let labels = self
            .labels
            .get(reader)
            .and_then(|labels| labels.get(&message_id))
            .cloned()
            .unwrap_or_default();
        (
            self.senders.get(&message_id).cloned(),
            self.recipients
                .get(&message_id)
                .cloned()
                .unwrap_or_default(),
            labels,
        )
    }
}

/// Which messages a batch builds.
#[derive(Clone, Copy)]
enum Hydration {
    Parsed,
    Full,
}

/// The shared facts each page reads from: `None` for a page that needs none
/// (missing, failed or empty), else its group's facts or the error that
/// failed this page.
type PageFacts = Vec<Option<Result<Arc<SharedFacts>, Arc<EmailErr>>>>;

impl<T, U, E, CS, Eam, B> EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailRepo,
    U: FrecencyQueryService,
    E: crate::domain::ports::EmailMessageEnqueuer,
    CS: crm::domain::service::CrmService,
    anyhow::Error: From<T::Err>,
{
    /// Each request's page of parsed messages, in request order.
    #[tracing::instrument(
        skip_all,
        fields(
            requests = requests.len(),
            message_ids = tracing::field::Empty,
            failed = tracing::field::Empty,
            missing = tracing::field::Empty,
        )
    )]
    pub(crate) async fn thread_pages_parsed(
        &self,
        requests: Vec<MessagePageRequest>,
    ) -> Vec<ThreadPageLoad<ParsedPage>> {
        let pages = self.read_thread_pages(&requests).await;
        let facts = self.load_page_facts(&pages, Hydration::Parsed).await;

        let loads: Vec<_> = pages
            .into_iter()
            .zip(facts)
            .map(|(page, facts)| {
                let ThreadPage {
                    thread_row,
                    message_rows,
                    reader,
                } = match page {
                    ThreadPageLoad::Found(page) => page,
                    ThreadPageLoad::Missing => return ThreadPageLoad::Missing,
                    ThreadPageLoad::Failed(error) => return ThreadPageLoad::Failed(error),
                };
                let facts = match facts {
                    None => {
                        return ThreadPageLoad::Found(ParsedPage {
                            row: thread_row,
                            messages: Vec::new(),
                        });
                    }
                    Some(Ok(facts)) => facts,
                    Some(Err(error)) => return ThreadPageLoad::Failed(error),
                };

                let messages = message_rows
                    .into_iter()
                    .map(|row| {
                        let (sender, recipients, labels) = facts.of(&reader, row.db_id);
                        parsed_message_from_row(row, sender, recipients, labels)
                    })
                    .collect();
                ThreadPageLoad::Found(ParsedPage {
                    row: thread_row,
                    messages,
                })
            })
            .collect();
        record_outcomes(&loads);
        loads
    }

    /// Each request's page of fully hydrated messages, in request order.
    #[tracing::instrument(
        skip_all,
        fields(
            requests = requests.len(),
            message_ids = tracing::field::Empty,
            failed = tracing::field::Empty,
            missing = tracing::field::Empty,
        )
    )]
    pub(crate) async fn thread_pages_full(
        &self,
        requests: Vec<MessagePageRequest>,
    ) -> Vec<ThreadPageLoad<Thread>> {
        let pages = self.read_thread_pages(&requests).await;
        // Draft visibility was decided while reading each page, so every row
        // on a page is hydrated.
        let facts = self.load_page_facts(&pages, Hydration::Full).await;

        let loads: Vec<_> = pages
            .into_iter()
            .zip(facts)
            .map(|(page, facts)| {
                let ThreadPage {
                    thread_row,
                    message_rows,
                    reader,
                } = match page {
                    ThreadPageLoad::Found(page) => page,
                    ThreadPageLoad::Missing => return ThreadPageLoad::Missing,
                    ThreadPageLoad::Failed(error) => return ThreadPageLoad::Failed(error),
                };
                let facts = match facts {
                    None => {
                        return ThreadPageLoad::Found(Thread {
                            row: thread_row,
                            messages: Vec::new(),
                        });
                    }
                    Some(Ok(facts)) => facts,
                    Some(Err(error)) => return ThreadPageLoad::Failed(error),
                };
                let Some(hydration) = &facts.hydration else {
                    return ThreadPageLoad::Failed(Arc::new(EmailErr::RepoErr(anyhow::anyhow!(
                        "full pages were read without their hydration"
                    ))));
                };

                let messages = message_rows
                    .into_iter()
                    .map(|row| {
                        let (sender, recipients, labels) = facts.of(&reader, row.db_id);
                        hydration.message(row, sender, recipients, labels)
                    })
                    .collect();
                ThreadPageLoad::Found(Thread {
                    row: thread_row,
                    messages,
                })
            })
            .collect();
        record_outcomes(&loads);
        loads
    }

    /// Each request's thread row and page of message rows, a few threads at
    /// a time. The inboxes a viewer reaches are read once per viewer.
    async fn read_thread_pages(
        &self,
        requests: &[MessagePageRequest],
    ) -> Vec<ThreadPageLoad<ThreadPage>> {
        let mut inboxes: HashMap<MacroUserIdStr<'static>, Result<Vec<Uuid>, Arc<EmailErr>>> =
            HashMap::new();
        for request in requests {
            let Ok(actor) = request.receipt.get_authenticated_user() else {
                continue;
            };
            if inboxes.contains_key(actor) {
                continue;
            }
            let actor_inboxes = self
                .email_repo
                .inboxes_for_macro_id(actor.clone())
                .await
                .map(|links| links.iter().map(|link| link.id).collect())
                .map_err(|error| Arc::new(EmailErr::RepoErr(anyhow::Error::from(error))));
            inboxes.insert(actor.clone(), actor_inboxes);
        }

        // The reads are built first: a closure inside the stream's type makes
        // the batch's future fail the `Send` check on its lifetimes.
        let reads: Vec<_> = requests
            .iter()
            .map(|request| {
                let actor_inboxes = request
                    .receipt
                    .get_authenticated_user()
                    .ok()
                    .and_then(|actor| inboxes.get(actor));
                async move {
                    let inbox_ids = match actor_inboxes {
                        Some(Ok(inbox_ids)) => Some(inbox_ids.as_slice()),
                        Some(Err(error)) => return ThreadPageLoad::Failed(Arc::clone(error)),
                        None => None,
                    };
                    match self.read_thread_page(request, inbox_ids).await {
                        Ok(Some(page)) => ThreadPageLoad::Found(page),
                        Ok(None) => ThreadPageLoad::Missing,
                        Err(error) => ThreadPageLoad::Failed(Arc::new(error)),
                    }
                }
            })
            .collect();
        stream::iter(reads)
            .buffered(CONCURRENT_THREAD_READS)
            .collect()
            .await
    }

    /// One thread's row and page of message rows as the receipt may see them.
    /// `inbox_ids` are the inboxes a signed-in viewer reaches; `None` for
    /// anyone else. `None` when the thread does not exist.
    async fn read_thread_page(
        &self,
        request: &MessagePageRequest,
        inbox_ids: Option<&[Uuid]>,
    ) -> Result<Option<ThreadPage>, EmailErr> {
        let receipt = &request.receipt;
        let requested_id = Uuid::parse_str(&receipt.entity().entity_id)
            .map_err(|e| EmailErr::RepoErr(anyhow::anyhow!("invalid thread id: {}", e)))?;

        // An entity share grants access to that entity only. Following a
        // retained thread's alias requires independent access to its entire
        // inbox.
        let thread_id = match inbox_ids {
            Some(inbox_ids) => self
                .email_repo
                .redirected_thread_id(requested_id, inbox_ids)
                .await
                .map_err(anyhow::Error::from)?
                .unwrap_or(requested_id),
            None => requested_id,
        };

        let Some(thread_row) = self
            .email_repo
            .thread_by_id(thread_id)
            .await
            .map_err(anyhow::Error::from)?
        else {
            return Ok(None);
        };

        let mut message_rows = self
            .email_repo
            .messages_by_thread_id_paginated(thread_id, request.offset, request.limit)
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

        let reader = label_reader(receipt).cloned();
        if message_rows.is_empty() {
            return Ok(Some(ThreadPage {
                thread_row,
                message_rows,
                reader,
            }));
        }

        // A reply in another inbox can reopen here when the viewer can edit
        // the conversation and the reply belongs to an inbox in their Drafts.
        let can_edit = is_owner
            || receipt
                .entity_permission()
                .allows_access_level(AccessLevel::Edit);
        if can_edit && let Some(inbox_ids) = inbox_ids {
            let message_ids: Vec<Uuid> = message_rows.iter().map(|row| row.db_id).collect();
            let reply_drafts = self
                .email_repo
                .cross_inbox_reply_drafts(&message_ids, inbox_ids, thread_id)
                .await
                .map_err(anyhow::Error::from)?;
            message_rows.extend(reply_drafts);
        }

        Ok(Some(ThreadPage {
            thread_row,
            message_rows,
            reader,
        }))
    }

    /// The shared facts of every page with messages. Pages are read in
    /// groups of whole pages of up to [`MESSAGE_IDS_PER_LOOKUP`] messages, one
    /// group after another, each lookup once per group. When a group's lookup
    /// fails, its pages are read again one by one, so a bad row fails only
    /// its own thread.
    async fn load_page_facts(
        &self,
        pages: &[ThreadPageLoad<ThreadPage>],
        hydration: Hydration,
    ) -> PageFacts {
        let mut facts: PageFacts = pages.iter().map(|_| None).collect();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut group_messages = 0;
        let mut message_count = 0;
        for (index, page) in pages.iter().enumerate() {
            let ThreadPageLoad::Found(page) = page else {
                continue;
            };
            if page.message_rows.is_empty() {
                continue;
            }
            message_count += page.message_rows.len();
            let starts_group = match groups.last() {
                None => true,
                Some(_) => group_messages + page.message_rows.len() > MESSAGE_IDS_PER_LOOKUP,
            };
            if starts_group {
                groups.push(Vec::new());
                group_messages = 0;
            }
            group_messages += page.message_rows.len();
            if let Some(group) = groups.last_mut() {
                group.push(index);
            }
        }
        tracing::Span::current().record("message_ids", message_count);

        let found = |index: usize| match &pages[index] {
            ThreadPageLoad::Found(page) => Some(page),
            ThreadPageLoad::Missing | ThreadPageLoad::Failed(_) => None,
        };
        for group in groups {
            let group_pages: Vec<&ThreadPage> =
                group.iter().filter_map(|&index| found(index)).collect();
            match self.load_shared_facts(&group_pages, hydration).await {
                Ok(shared) => {
                    let shared = Arc::new(shared);
                    for index in group {
                        facts[index] = Some(Ok(Arc::clone(&shared)));
                    }
                }
                Err(error) if group.len() == 1 => {
                    facts[group[0]] = Some(Err(Arc::new(error)));
                }
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        pages = group.len(),
                        "a shared message lookup failed; reading its pages one by one"
                    );
                    for index in group {
                        let Some(page) = found(index) else {
                            continue;
                        };
                        let page_facts = self
                            .load_shared_facts(&[page], hydration)
                            .await
                            .map(Arc::new)
                            .map_err(Arc::new);
                        facts[index] = Some(page_facts);
                    }
                }
            }
        }
        facts
    }

    /// Senders, recipients and labels of `pages`' messages, and for full
    /// pages what hydration adds: each lookup once over all of them, labels
    /// once per reader, at most two lookups at a time.
    async fn load_shared_facts(
        &self,
        pages: &[&ThreadPage],
        hydration: Hydration,
    ) -> Result<SharedFacts, EmailErr> {
        let rows = unique_rows(pages);
        let message_ids: Vec<Uuid> = rows.iter().map(|row| row.db_id).collect();

        let (senders, recipients) = tokio::try_join!(
            by_id_chunks(&message_ids, |ids| self
                .email_repo
                .senders_by_message_ids(ids)),
            by_id_chunks(&message_ids, |ids| self
                .email_repo
                .recipients_by_message_ids(ids)),
        )?;

        let mut ids_by_reader: HashMap<&LabelReader, Vec<Uuid>> = HashMap::new();
        let mut seen: HashSet<(&LabelReader, Uuid)> = HashSet::new();
        for page in pages {
            for row in &page.message_rows {
                if seen.insert((&page.reader, row.db_id)) {
                    ids_by_reader
                        .entry(&page.reader)
                        .or_default()
                        .push(row.db_id);
                }
            }
        }

        let mut labels = HashMap::with_capacity(ids_by_reader.len());
        for (reader, ids) in ids_by_reader {
            let reader_labels = by_id_chunks(&ids, |ids| {
                self.email_repo.labels_by_message_ids(ids, reader.as_ref())
            })
            .await?;
            labels.insert(reader.clone(), reader_labels);
        }

        let hydration = match hydration {
            Hydration::Parsed => None,
            Hydration::Full => Some(
                self.load_message_hydration(&rows, LookupConcurrency::TwoAtATime)
                    .await?,
            ),
        };

        Ok(SharedFacts {
            senders,
            recipients,
            labels,
            hydration,
        })
    }
}

/// Every page's message rows, each message once.
fn unique_rows<'pages>(pages: &[&'pages ThreadPage]) -> Vec<&'pages MessageRow> {
    let mut seen = HashSet::new();
    pages
        .iter()
        .flat_map(|page| &page.message_rows)
        .filter(|row| seen.insert(row.db_id))
        .collect()
}

/// Record on the batch's span how many pages failed and how many threads
/// were missing.
fn record_outcomes<T>(loads: &[ThreadPageLoad<T>]) {
    let failed = loads
        .iter()
        .filter(|load| matches!(load, ThreadPageLoad::Failed(_)))
        .count();
    let missing = loads
        .iter()
        .filter(|load| matches!(load, ThreadPageLoad::Missing))
        .count();
    let span = tracing::Span::current();
    span.record("failed", failed);
    span.record("missing", missing);
}
