use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use async_graphql::dataloader::{DataLoader, HashMapCache, Loader};
use email::domain::{
    models::{EmailThreadMailProjection, EmailThreadMetadata, Message, ParsedMessage},
    ports::{
        EmailContentService, EmailThreadMailProjectionService, EmailThreadMetadataService,
        MessagePageRequest, ThreadPageLoad,
    },
};
use entity_access::domain::{
    models::{EntityAccessReceipt, ViewAccessLevel},
    ports::EntityAccessService,
};
use futures::future::BoxFuture;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

use self::thread_access::{
    ThreadAccess, ThreadAccessKey, ThreadAccessLoader, thread_access_loader,
};

mod thread_access;

/// How much message content one email-content batch may request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmailContentLimits {
    /// Most threads (or latest-message requests) in one batch.
    pub max_keys: usize,
    /// Most messages requested across one batch.
    pub max_messages: usize,
}

impl EmailContentLimits {
    /// One GraphQL operation: 20 threads, 100 messages.
    pub const PER_OPERATION: Self = Self {
        max_keys: 20,
        max_messages: 100,
    };
}
const MAX_EMAIL_THREAD_METADATA_KEYS: usize = 500;
const MAX_EMAIL_THREAD_MAIL_PROJECTION_KEYS: usize = 500;

/// Why a Soup email thread's metadata or Mail projection was not returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailThreadUnavailable {
    /// The viewer has no access to the thread.
    NoAccess,
    /// The access check found no such thread.
    ThreadNotFound,
    /// The viewer may read the thread, but the email service returned no row
    /// for it.
    NoRow,
    /// The access check failed. Details are logged, never exposed.
    AccessCheckFailed,
    /// Loading the authorized threads failed. Details are logged, never exposed.
    LoadFailed,
}

/// Canonical metadata loaded for one Soup email thread.
#[derive(Debug, Clone)]
pub enum EmailThreadMetadataLoad {
    /// The canonical thread metadata was found.
    Found(EmailThreadMetadata),
    /// The metadata was not returned to this viewer.
    Unavailable(EmailThreadUnavailable),
}

/// Reader used by lazy Soup email-thread metadata fields.
pub trait SoupEmailThreadMetadataEdgeReader: Send + Sync + 'static {
    /// Load canonical metadata for authorized threads on behalf of `user_id`.
    fn get_email_thread_metadata<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> impl Future<Output = HashMap<Uuid, EmailThreadMetadataLoad>> + Send + 'a;
}

/// Mail projection data loaded for one Soup email thread.
#[derive(Debug, Clone)]
pub enum EmailThreadMailProjectionLoad {
    /// The Mail projection data was found.
    Found(Arc<EmailThreadMailProjection>),
    /// The projection was not returned to this viewer.
    Unavailable(EmailThreadUnavailable),
}

/// Reader used by offline Mail cache facts and canonical preview fields.
pub trait SoupEmailThreadMailProjectionEdgeReader: Send + Sync + 'static {
    /// Load Mail projection data for authorized threads on behalf of `user_id`.
    fn get_email_thread_mail_projections<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> impl Future<Output = HashMap<Uuid, EmailThreadMailProjectionLoad>> + Send + 'a;
}

/// Combined reader capability required by the complete Soup email-thread edge.
pub trait SoupEmailEdgeReader:
    SoupEmailContentEdgeReader + SoupEmailThreadMailProjectionEdgeReader
{
}

impl<T> SoupEmailEdgeReader for T where
    T: SoupEmailContentEdgeReader + SoupEmailThreadMailProjectionEdgeReader
{
}

/// A message returned by the email-content edge.
#[derive(Debug, Clone)]
pub struct EmailContentMessage {
    parsed: ParsedMessage,
    full: Option<Message>,
}

impl EmailContentMessage {
    pub(crate) fn parsed(&self) -> &ParsedMessage {
        &self.parsed
    }

    pub(crate) fn full(&self) -> Option<&Message> {
        self.full.as_ref()
    }
}

impl From<ParsedMessage> for EmailContentMessage {
    fn from(parsed: ParsedMessage) -> Self {
        Self { parsed, full: None }
    }
}

impl From<Message> for EmailContentMessage {
    fn from(full: Message) -> Self {
        Self {
            parsed: ParsedMessage::from(&full),
            full: Some(full),
        }
    }
}

/// Result of loading content messages for one email thread.
#[derive(Debug, Clone)]
pub enum EmailContentLoad {
    /// The thread has a content-message page, which may be empty.
    Found(Vec<EmailContentMessage>),
    /// The thread is absent or inaccessible.
    Missing,
    /// An internal failure occurred. Details are logged, never exposed.
    Failed,
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
enum EmailContentRequest {
    Latest,
    Page { offset: u32, limit: u32 },
}

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
enum EmailContentHydration {
    Parsed,
    Full,
}

/// A request for content messages belonging to an email thread.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct EmailContentKey {
    /// Email thread ID.
    pub thread_id: Uuid,
    request: EmailContentRequest,
    hydration: EmailContentHydration,
}

impl EmailContentKey {
    /// Request the newest non-draft content message for a thread.
    pub fn latest(thread_id: Uuid) -> Self {
        Self {
            thread_id,
            request: EmailContentRequest::Latest,
            hydration: EmailContentHydration::Parsed,
        }
    }

    /// Request the newest fully hydrated non-draft content message for a thread.
    pub fn latest_full(thread_id: Uuid) -> Self {
        Self {
            thread_id,
            request: EmailContentRequest::Latest,
            hydration: EmailContentHydration::Full,
        }
    }

    /// Request a paginated lightweight content-message page for a thread.
    pub fn page(thread_id: Uuid, offset: u32, limit: u32) -> Self {
        Self {
            thread_id,
            request: EmailContentRequest::Page { offset, limit },
            hydration: EmailContentHydration::Parsed,
        }
    }

    /// Request a paginated fully hydrated content-message page for a thread.
    pub fn page_full(thread_id: Uuid, offset: u32, limit: u32) -> Self {
        Self {
            thread_id,
            request: EmailContentRequest::Page { offset, limit },
            hydration: EmailContentHydration::Full,
        }
    }

    /// Whether this request requires fully hydrated messages.
    pub fn requires_full_payload(self) -> bool {
        self.hydration == EmailContentHydration::Full
    }

    fn requested_message_count(self) -> usize {
        match self.request {
            EmailContentRequest::Latest => 1,
            EmailContentRequest::Page { limit, .. } => limit as usize,
        }
    }

    fn page_params(self) -> Option<(i64, i64)> {
        match self.request {
            EmailContentRequest::Latest => None,
            EmailContentRequest::Page { offset, limit } => {
                Some((i64::from(offset), i64::from(limit)))
            }
        }
    }
}

/// Reader used by the Soup email-content GraphQL edge.
pub trait SoupEmailContentEdgeReader:
    SoupEmailThreadMetadataEdgeReader + Send + Sync + 'static
{
    /// Load content for authorized threads on behalf of `user_id`.
    fn get_email_content<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        keys: Vec<EmailContentKey>,
    ) -> impl Future<Output = HashMap<EmailContentKey, EmailContentLoad>> + Send + 'a;
}

/// Schema-only reader that treats every thread as missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpSoupEmailContentEdgeReader;

impl SoupEmailContentEdgeReader for NoOpSoupEmailContentEdgeReader {
    async fn get_email_content(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        keys: Vec<EmailContentKey>,
    ) -> HashMap<EmailContentKey, EmailContentLoad> {
        keys.into_iter()
            .map(|key| (key, EmailContentLoad::Missing))
            .collect()
    }
}

impl SoupEmailThreadMetadataEdgeReader for NoOpSoupEmailContentEdgeReader {
    async fn get_email_thread_metadata(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> HashMap<Uuid, EmailThreadMetadataLoad> {
        thread_ids
            .into_iter()
            .map(|thread_id| {
                (
                    thread_id,
                    EmailThreadMetadataLoad::Unavailable(EmailThreadUnavailable::NoRow),
                )
            })
            .collect()
    }
}

impl SoupEmailThreadMailProjectionEdgeReader for NoOpSoupEmailContentEdgeReader {
    async fn get_email_thread_mail_projections(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> HashMap<Uuid, EmailThreadMailProjectionLoad> {
        thread_ids
            .into_iter()
            .map(|thread_id| {
                (
                    thread_id,
                    EmailThreadMailProjectionLoad::Unavailable(EmailThreadUnavailable::NoRow),
                )
            })
            .collect()
    }
}

/// GraphQL email-content reader backed by the email domain service and the
/// canonical entity-access service.
#[derive(Clone)]
pub struct EmailServiceEmailContentReader<S, A> {
    email_service: Arc<S>,
    thread_access: Arc<DataLoader<ThreadAccessLoader<A>>>,
}

impl<S, A: EntityAccessService> EmailServiceEmailContentReader<S, A> {
    /// Create one request's email-content reader from services supplied by the
    /// application composition root. Its readers share one access check per
    /// batch of threads.
    ///
    /// `viewer_id` is the viewer's opaque account id (`macro_user.id`), recorded
    /// on the access check's span instead of the email-bearing user id.
    pub fn new(
        email_service: Arc<S>,
        entity_access_service: Arc<A>,
        viewer_id: Option<Uuid>,
    ) -> Self {
        Self {
            email_service,
            thread_access: Arc::new(thread_access_loader(entity_access_service, viewer_id)),
        }
    }

    /// Each requested thread's View access for `user_id`.
    async fn thread_access(
        &self,
        user_id: &MacroUserIdStr<'static>,
        thread_ids: &HashSet<Uuid>,
    ) -> HashMap<Uuid, ThreadAccess> {
        let keys = thread_ids.iter().map(|thread_id| ThreadAccessKey {
            user_id: user_id.clone(),
            thread_id: *thread_id,
        });
        let Ok(access) = self.thread_access.load_many(keys).await;
        access
            .into_iter()
            .map(|(key, access)| (key.thread_id, access))
            .collect()
    }
}

impl<S, A> SoupEmailThreadMetadataEdgeReader for EmailServiceEmailContentReader<S, A>
where
    S: EmailThreadMetadataService,
    A: EntityAccessService,
{
    async fn get_email_thread_metadata(
        &self,
        user_id: &MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> HashMap<Uuid, EmailThreadMetadataLoad> {
        let thread_ids = thread_ids.into_iter().collect::<HashSet<_>>();
        let mut access = self.thread_access(user_id, &thread_ids).await;
        let mut loads = HashMap::with_capacity(thread_ids.len());
        let mut authorized = Vec::new();
        let mut authorized_ids = Vec::new();

        for thread_id in thread_ids {
            match access.remove(&thread_id).unwrap_or(ThreadAccess::Failed) {
                ThreadAccess::Granted(receipt) => {
                    authorized.push(receipt);
                    authorized_ids.push(thread_id);
                }
                ThreadAccess::NoAccess => {
                    loads.insert(
                        thread_id,
                        EmailThreadMetadataLoad::Unavailable(EmailThreadUnavailable::NoAccess),
                    );
                }
                ThreadAccess::NotFound => {
                    loads.insert(
                        thread_id,
                        EmailThreadMetadataLoad::Unavailable(
                            EmailThreadUnavailable::ThreadNotFound,
                        ),
                    );
                }
                ThreadAccess::Failed => {
                    loads.insert(
                        thread_id,
                        EmailThreadMetadataLoad::Unavailable(
                            EmailThreadUnavailable::AccessCheckFailed,
                        ),
                    );
                }
            }
        }

        if authorized.is_empty() {
            return loads;
        }

        match self
            .email_service
            .get_email_thread_metadata(authorized)
            .await
        {
            Ok(mut metadata) => {
                for thread_id in authorized_ids {
                    let load = metadata.remove(&thread_id).map_or(
                        EmailThreadMetadataLoad::Unavailable(EmailThreadUnavailable::NoRow),
                        EmailThreadMetadataLoad::Found,
                    );
                    loads.insert(thread_id, load);
                }
            }
            Err(error) => {
                tracing::error!(error = ?error, "bulk email thread metadata load failed");
                loads.extend(authorized_ids.into_iter().map(|thread_id| {
                    (
                        thread_id,
                        EmailThreadMetadataLoad::Unavailable(EmailThreadUnavailable::LoadFailed),
                    )
                }));
            }
        }

        loads
    }
}

impl<S, A> SoupEmailThreadMailProjectionEdgeReader for EmailServiceEmailContentReader<S, A>
where
    S: EmailThreadMailProjectionService,
    A: EntityAccessService,
{
    async fn get_email_thread_mail_projections(
        &self,
        user_id: &MacroUserIdStr<'static>,
        thread_ids: Vec<Uuid>,
    ) -> HashMap<Uuid, EmailThreadMailProjectionLoad> {
        let thread_ids = thread_ids.into_iter().collect::<HashSet<_>>();
        let mut access = self.thread_access(user_id, &thread_ids).await;
        let mut loads = HashMap::with_capacity(thread_ids.len());
        let mut authorized = Vec::new();
        let mut authorized_ids = Vec::new();

        for thread_id in thread_ids {
            match access.remove(&thread_id).unwrap_or(ThreadAccess::Failed) {
                ThreadAccess::Granted(receipt) => {
                    authorized.push(receipt);
                    authorized_ids.push(thread_id);
                }
                ThreadAccess::NoAccess => {
                    loads.insert(
                        thread_id,
                        EmailThreadMailProjectionLoad::Unavailable(
                            EmailThreadUnavailable::NoAccess,
                        ),
                    );
                }
                ThreadAccess::NotFound => {
                    loads.insert(
                        thread_id,
                        EmailThreadMailProjectionLoad::Unavailable(
                            EmailThreadUnavailable::ThreadNotFound,
                        ),
                    );
                }
                ThreadAccess::Failed => {
                    loads.insert(
                        thread_id,
                        EmailThreadMailProjectionLoad::Unavailable(
                            EmailThreadUnavailable::AccessCheckFailed,
                        ),
                    );
                }
            }
        }

        if authorized.is_empty() {
            return loads;
        }

        match self
            .email_service
            .get_email_thread_mail_projections(user_id.clone(), authorized)
            .await
        {
            Ok(mut projections) => {
                for thread_id in authorized_ids {
                    let load = projections.remove(&thread_id).map_or(
                        EmailThreadMailProjectionLoad::Unavailable(EmailThreadUnavailable::NoRow),
                        |projection| EmailThreadMailProjectionLoad::Found(Arc::new(projection)),
                    );
                    loads.insert(thread_id, load);
                }
            }
            Err(error) => {
                tracing::error!(error = ?error, "bulk email thread Mail projection load failed");
                loads.extend(authorized_ids.into_iter().map(|thread_id| {
                    (
                        thread_id,
                        EmailThreadMailProjectionLoad::Unavailable(
                            EmailThreadUnavailable::LoadFailed,
                        ),
                    )
                }));
            }
        }

        loads
    }
}

impl<S, A> SoupEmailContentEdgeReader for EmailServiceEmailContentReader<S, A>
where
    S: EmailContentService + EmailThreadMetadataService,
    A: EntityAccessService,
{
    async fn get_email_content(
        &self,
        user_id: &MacroUserIdStr<'static>,
        keys: Vec<EmailContentKey>,
    ) -> HashMap<EmailContentKey, EmailContentLoad> {
        let thread_ids = keys.iter().map(|key| key.thread_id).collect::<HashSet<_>>();
        let mut access = self.thread_access(user_id, &thread_ids).await;

        let mut authorized = HashMap::with_capacity(thread_ids.len());
        let mut missing = HashSet::new();
        let mut failed = HashSet::new();

        for thread_id in thread_ids {
            match access.remove(&thread_id).unwrap_or(ThreadAccess::Failed) {
                ThreadAccess::Granted(receipt) => {
                    authorized.insert(thread_id, receipt);
                }
                ThreadAccess::NoAccess | ThreadAccess::NotFound => {
                    missing.insert(thread_id);
                }
                ThreadAccess::Failed => {
                    failed.insert(thread_id);
                }
            }
        }

        let mut loads = HashMap::with_capacity(keys.len());
        let mut latest_parsed_requests = Vec::new();
        let mut latest_full_requests = Vec::new();
        let mut page_requests = Vec::new();

        for key in keys {
            let Some(receipt) = authorized.get(&key.thread_id).cloned() else {
                let load = if missing.contains(&key.thread_id) {
                    EmailContentLoad::Missing
                } else {
                    debug_assert!(failed.contains(&key.thread_id));
                    EmailContentLoad::Failed
                };
                loads.insert(key, load);
                continue;
            };

            match (key.request, key.hydration) {
                (EmailContentRequest::Latest, EmailContentHydration::Parsed) => {
                    latest_parsed_requests.push((key, receipt));
                }
                (EmailContentRequest::Latest, EmailContentHydration::Full) => {
                    latest_full_requests.push((key, receipt));
                }
                (EmailContentRequest::Page { .. }, _) => page_requests.push((key, receipt)),
            }
        }

        if !latest_parsed_requests.is_empty() {
            let receipts = latest_parsed_requests
                .iter()
                .map(|(_, receipt)| receipt.clone())
                .collect();
            match self
                .email_service
                .get_latest_messages_parsed(receipts)
                .await
            {
                Ok(mut messages) => {
                    for (key, _) in latest_parsed_requests {
                        let load = messages
                            .remove(&key.thread_id)
                            .map_or(EmailContentLoad::Missing, |message| {
                                EmailContentLoad::Found(vec![message.into()])
                            });
                        loads.insert(key, load);
                    }
                }
                Err(error) => {
                    tracing::error!(error = ?error, "bulk latest parsed email content load failed");
                    loads.extend(
                        latest_parsed_requests
                            .into_iter()
                            .map(|(key, _)| (key, EmailContentLoad::Failed)),
                    );
                }
            }
        }

        if !latest_full_requests.is_empty() {
            let receipts = latest_full_requests
                .iter()
                .map(|(_, receipt)| receipt.clone())
                .collect();
            match self.email_service.get_latest_messages_full(receipts).await {
                Ok(mut messages) => {
                    for (key, _) in latest_full_requests {
                        let load = messages
                            .remove(&key.thread_id)
                            .map_or(EmailContentLoad::Missing, |message| {
                                EmailContentLoad::Found(vec![message.into()])
                            });
                        loads.insert(key, load);
                    }
                }
                Err(error) => {
                    tracing::error!(error = ?error, "bulk latest full email content load failed");
                    loads.extend(
                        latest_full_requests
                            .into_iter()
                            .map(|(key, _)| (key, EmailContentLoad::Failed)),
                    );
                }
            }
        }

        // One batch per hydration: the email service reads each thread's own
        // rows a few threads at a time and everything looked up by message id
        // once for the batch, so a backfill page holds a few pool connections.
        let (parsed_requests, full_requests): (Vec<_>, Vec<_>) = page_requests
            .into_iter()
            .partition(|(key, _)| key.hydration == EmailContentHydration::Parsed);

        if !parsed_requests.is_empty() {
            let (keys, requests) = message_page_requests(parsed_requests);
            let pages = self.email_service.get_message_pages_parsed(requests).await;
            loads.extend(page_loads(keys, pages));
        }

        if !full_requests.is_empty() {
            let (keys, requests) = message_page_requests(full_requests);
            let pages = self.email_service.get_message_pages_full(requests).await;
            loads.extend(page_loads(keys, pages));
        }

        loads
    }
}

/// The email service's page requests for `requests`, with their keys in the
/// same order.
fn message_page_requests(
    requests: Vec<(EmailContentKey, EntityAccessReceipt<ViewAccessLevel>)>,
) -> (Vec<EmailContentKey>, Vec<MessagePageRequest>) {
    requests
        .into_iter()
        .map(|(key, receipt)| {
            let (offset, limit) = key
                .page_params()
                .expect("page requests always have pagination parameters");
            (
                key,
                MessagePageRequest {
                    receipt,
                    offset,
                    limit,
                },
            )
        })
        .unzip()
}

/// Each key's load from the page the email service returned for it.
fn page_loads<M>(
    keys: Vec<EmailContentKey>,
    pages: Vec<ThreadPageLoad<Vec<M>>>,
) -> Vec<(EmailContentKey, EmailContentLoad)>
where
    EmailContentMessage: From<M>,
{
    if keys.len() != pages.len() {
        tracing::error!(
            requests = keys.len(),
            pages = pages.len(),
            "the email service returned another number of pages than requested"
        );
        return keys
            .into_iter()
            .map(|key| (key, EmailContentLoad::Failed))
            .collect();
    }

    // A lookup the batch shares fails its pages with one error: log each
    // error once, with how many threads it failed.
    let mut failures: Vec<(Arc<email::domain::models::EmailErr>, Vec<Uuid>)> = Vec::new();
    let loads = keys
        .into_iter()
        .zip(pages)
        .map(|(key, page)| {
            let load = match page {
                ThreadPageLoad::Found(messages) => EmailContentLoad::Found(
                    messages
                        .into_iter()
                        .map(EmailContentMessage::from)
                        .collect(),
                ),
                ThreadPageLoad::Missing => EmailContentLoad::Missing,
                ThreadPageLoad::Failed(error) => {
                    match failures
                        .iter_mut()
                        .find(|(logged, _)| Arc::ptr_eq(logged, &error))
                    {
                        Some((_, threads)) => threads.push(key.thread_id),
                        None => failures.push((error, vec![key.thread_id])),
                    }
                    EmailContentLoad::Failed
                }
            };
            (key, load)
        })
        .collect();

    for (error, threads) in failures {
        tracing::error!(
            thread_count = threads.len(),
            first_thread_id = ?threads.first(),
            error = ?error,
            "paginated email content load failed"
        );
    }
    loads
}

/// Spawns a DataLoader batch in the span of the field that started it, so the
/// batch's logs stay in the request's trace.
fn spawn_in_current_span(batch: BoxFuture<'static, ()>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(batch.in_current_span())
}

/// DataLoader for canonical metadata attached to Soup email threads.
pub struct EmailThreadMetadataLoader<R> {
    user_id: MacroUserIdStr<'static>,
    viewer_id: Option<Uuid>,
    reader: R,
}

impl<R> EmailThreadMetadataLoader<R> {
    /// Create a metadata DataLoader scoped to the requesting user.
    ///
    /// `viewer_id` is the viewer's opaque account id (`macro_user.id`), logged
    /// instead of the email-bearing `user_id` when a thread is unavailable.
    pub fn new(user_id: MacroUserIdStr<'static>, viewer_id: Option<Uuid>, reader: R) -> Self {
        Self {
            user_id,
            viewer_id,
            reader,
        }
    }
}

impl<R> Loader<Uuid> for EmailThreadMetadataLoader<R>
where
    R: SoupEmailThreadMetadataEdgeReader,
{
    type Value = EmailThreadMetadataLoad;
    type Error = std::convert::Infallible;

    async fn load(&self, keys: &[Uuid]) -> Result<HashMap<Uuid, Self::Value>, Self::Error> {
        let loads = self
            .reader
            .get_email_thread_metadata(&self.user_id, keys.to_vec())
            .await;
        for (thread_id, load) in &loads {
            if let EmailThreadMetadataLoad::Unavailable(reason) = load {
                tracing::warn!(
                    %thread_id,
                    viewer_id = self.viewer_id.map(tracing::field::display),
                    ?reason,
                    "email thread metadata unavailable"
                );
            }
        }
        Ok(loads)
    }
}

/// The request's canonical email-thread metadata loader. It can cache, but
/// its cache starts off: see [`email_thread_metadata_loader`].
pub type EmailThreadMetadataDataLoader<R> = DataLoader<EmailThreadMetadataLoader<R>, HashMapCache>;

/// The request's Mail projection loader. It can cache, but its cache starts
/// off: see [`email_thread_mail_projection_loader`].
pub type EmailThreadMailProjectionDataLoader<R> =
    DataLoader<EmailThreadMailProjectionLoader<R>, HashMapCache>;

/// Build a canonical email-thread metadata DataLoader scoped to the requesting user.
///
/// Its cache starts off: subscription connection data outlives one payload,
/// and a request may mutate a thread between two reads. A query-only request
/// (a streamed sync page) turns it on with `enable_all_cache(true)` so a
/// page's prefetched metadata serves its threads' fields.
pub fn email_thread_metadata_loader<R>(
    user_id: MacroUserIdStr<'static>,
    viewer_id: Option<Uuid>,
    reader: R,
) -> EmailThreadMetadataDataLoader<R>
where
    R: SoupEmailThreadMetadataEdgeReader,
{
    let loader = DataLoader::with_cache(
        EmailThreadMetadataLoader::new(user_id, viewer_id, reader),
        spawn_in_current_span,
        HashMapCache::default(),
    )
    .max_batch_size(MAX_EMAIL_THREAD_METADATA_KEYS);
    loader.enable_all_cache(false);
    loader
}

/// DataLoader for Mail-specific cache facts and canonical previews.
pub struct EmailThreadMailProjectionLoader<R> {
    user_id: MacroUserIdStr<'static>,
    viewer_id: Option<Uuid>,
    reader: R,
}

impl<R> EmailThreadMailProjectionLoader<R> {
    /// Create a Mail projection DataLoader scoped to the requesting user.
    ///
    /// `viewer_id` is the viewer's opaque account id (`macro_user.id`), logged
    /// instead of the email-bearing `user_id` when a thread is unavailable.
    pub fn new(user_id: MacroUserIdStr<'static>, viewer_id: Option<Uuid>, reader: R) -> Self {
        Self {
            user_id,
            viewer_id,
            reader,
        }
    }
}

impl<R> Loader<Uuid> for EmailThreadMailProjectionLoader<R>
where
    R: SoupEmailThreadMailProjectionEdgeReader,
{
    type Value = EmailThreadMailProjectionLoad;
    type Error = std::convert::Infallible;

    async fn load(&self, keys: &[Uuid]) -> Result<HashMap<Uuid, Self::Value>, Self::Error> {
        let loads = self
            .reader
            .get_email_thread_mail_projections(&self.user_id, keys.to_vec())
            .await;
        for (thread_id, load) in &loads {
            if let EmailThreadMailProjectionLoad::Unavailable(reason) = load {
                tracing::warn!(
                    %thread_id,
                    viewer_id = self.viewer_id.map(tracing::field::display),
                    ?reason,
                    "email thread Mail projection unavailable"
                );
            }
        }
        Ok(loads)
    }
}

/// Build a Mail projection DataLoader scoped to the requesting user.
///
/// Its cache starts off, as [`email_thread_metadata_loader`]'s does.
pub fn email_thread_mail_projection_loader<R>(
    user_id: MacroUserIdStr<'static>,
    viewer_id: Option<Uuid>,
    reader: R,
) -> EmailThreadMailProjectionDataLoader<R>
where
    R: SoupEmailThreadMailProjectionEdgeReader,
{
    let loader = DataLoader::with_cache(
        EmailThreadMailProjectionLoader::new(user_id, viewer_id, reader),
        spawn_in_current_span,
        HashMapCache::default(),
    )
    .max_batch_size(MAX_EMAIL_THREAD_MAIL_PROJECTION_KEYS);
    loader.enable_all_cache(false);
    loader
}

/// DataLoader for adaptively hydrated content messages attached to Soup email threads.
pub struct EmailContentLoader<R> {
    user_id: MacroUserIdStr<'static>,
    reader: R,
    limits: EmailContentLimits,
}

/// Error returned when a GraphQL operation exceeds the email-content cost cap.
#[derive(Debug)]
pub struct EmailContentLoaderError {
    key_count: usize,
    message_count: usize,
    limits: EmailContentLimits,
}

impl std::fmt::Display for EmailContentLoaderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.key_count > self.limits.max_keys {
            return write!(
                formatter,
                "email content edge supports at most {} requests per operation (received {})",
                self.limits.max_keys, self.key_count
            );
        }

        write!(
            formatter,
            "email content edge supports at most {} requested messages per operation (received {})",
            self.limits.max_messages, self.message_count
        )
    }
}

impl std::error::Error for EmailContentLoaderError {}

impl<R> EmailContentLoader<R> {
    /// Create a DataLoader scoped to the requesting user.
    pub fn new(user_id: MacroUserIdStr<'static>, reader: R, limits: EmailContentLimits) -> Self {
        Self {
            user_id,
            reader,
            limits,
        }
    }
}

impl<R> Loader<EmailContentKey> for EmailContentLoader<R>
where
    R: SoupEmailContentEdgeReader,
{
    type Value = EmailContentLoad;
    type Error = Arc<EmailContentLoaderError>;

    async fn load(
        &self,
        keys: &[EmailContentKey],
    ) -> Result<HashMap<EmailContentKey, Self::Value>, Self::Error> {
        let message_count = keys.iter().map(|key| key.requested_message_count()).sum();
        let limits = self.limits;
        if keys.len() > limits.max_keys || message_count > limits.max_messages {
            tracing::warn!(
                key_count = keys.len(),
                message_count,
                max_key_count = limits.max_keys,
                max_message_count = limits.max_messages,
                "rejecting oversized Soup email content batch"
            );
            return Err(Arc::new(EmailContentLoaderError {
                key_count: keys.len(),
                message_count,
                limits,
            }));
        }

        Ok(self
            .reader
            .get_email_content(&self.user_id, keys.to_vec())
            .await)
    }
}

/// Build an email-content DataLoader scoped to the requesting user. A batch
/// over `limits` fails whole: the loader takes no `max_batch_size`, which
/// would split an oversized operation into batches that each pass.
pub fn email_content_loader<R>(
    user_id: MacroUserIdStr<'static>,
    reader: R,
    limits: EmailContentLimits,
) -> DataLoader<EmailContentLoader<R>>
where
    R: SoupEmailContentEdgeReader,
{
    DataLoader::new(
        EmailContentLoader::new(user_id, reader, limits),
        spawn_in_current_span,
    )
}

#[cfg(test)]
mod test;
