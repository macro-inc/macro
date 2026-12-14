//! A [`NotionApi`] over Notion's REST API: request shapes, decoding,
//! pacing and retries, independent of how requests reach Notion.

use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use http::{Method, StatusCode};
use rand::RngExt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use import_notion_core::model::{
    CutReferences, NotionDataSource, NotionId, NotionPage, NotionUser, PageMarkdown, Paged,
    ReferenceKind, RowsNext, RowsPage, SearchHit, SearchObject,
};
use import_notion_core::ports::{NotionApi, NotionError};

use import_notion_core::views::{NotionView, ViewScope};

mod wire;

use wire::{
    WireDataSource, WireDatabase, WireError, WireList, WireMarkdown, WireObject, WirePage,
    WirePropertyItem, WireUser, WireValue,
};

/// The Notion API version the wire shapes follow (the data sources API).
pub const NOTION_VERSION: &str = "2026-03-11";

/// The spacing between requests on one connection: Notion allows about
/// three requests a second per integration.
pub const NOTION_REQUEST_INTERVAL: Duration = Duration::from_millis(340);

/// Notion's largest page size.
const PAGE_SIZE: u8 = 100;

/// Attempts per request before a rate limit or transient failure is final.
const MAX_ATTEMPTS: u8 = 5;

/// The first retry's delay when Notion does not say how long to wait.
const BASE_BACKOFF: Duration = Duration::from_millis(500);

/// The longest backoff between attempts.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// The most random delay added to a backoff, in milliseconds.
const MAX_JITTER_MILLIS: u64 = 250;

/// How much of an error body is kept.
const ERROR_BODY_CHARS: usize = 500;

/// Pages of one property's people or related pages read before the client
/// gives up on it; 100 each.
const REFERENCE_PAGES: usize = 100;

/// Notion's `rate_limit_reason` for a connection whose API access it
/// restricted: retrying does not help.
const REQUEST_BLOCKED: &str = "public_api_request_blocked";

/// A request the importer makes to Notion. The client can send nothing
/// else: every variant is a read (a `GET`, or one of the two `POST`s Notion
/// uses for reads, search and data source queries), so an import can never
/// modify or delete anything in the user's Notion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotionRead {
    /// `POST /v1/search` with a search body.
    Search(serde_json::Value),
    /// `GET /v1/pages/{id}`.
    Page(NotionId),
    /// `GET /v1/pages/{id}/markdown`.
    PageMarkdown(NotionId),
    /// `GET /v1/pages/{page}/properties/{property}`, one page of references.
    PageProperty {
        /// The page.
        page: NotionId,
        /// The property's id, as Notion encodes it in paths.
        property: String,
        /// Where the previous page of references ended.
        cursor: Option<String>,
    },
    /// `GET /v1/data_sources/{id}`.
    DataSource(NotionId),
    /// `POST /v1/data_sources/{id}/query` with a query body.
    QueryDataSource {
        /// The data source.
        id: NotionId,
        /// The filter, sorts and cursor.
        body: serde_json::Value,
    },
    /// `GET /v1/databases/{id}`.
    Database(NotionId),
    /// `GET /v1/views`, scoped to a database or data source.
    ListViews {
        /// Which container or source to list.
        scope: ViewScope,
        /// Pagination cursor.
        cursor: Option<String>,
    },
    /// `GET /v1/views/{id}` with full saved configuration.
    RetrieveView(NotionId),
    /// `GET /v1/users`, one page of members.
    Users {
        /// Where the previous page of members ended.
        cursor: Option<String>,
    },
}

/// Which Notion endpoint a [`NotionRead`] calls, without its ids, cursor or
/// body: the only description of a request that spans and logs carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum NotionEndpoint {
    /// `POST /v1/search`.
    Search,
    /// `GET /v1/pages/{id}`.
    Page,
    /// `GET /v1/pages/{id}/markdown`.
    PageMarkdown,
    /// `GET /v1/pages/{page}/properties/{property}`.
    PageProperty,
    /// `GET /v1/data_sources/{id}`.
    DataSource,
    /// `POST /v1/data_sources/{id}/query`.
    QueryDataSource,
    /// `GET /v1/databases/{id}`.
    Database,
    /// `GET /v1/views`.
    ListViews,
    /// `GET /v1/views/{id}`.
    RetrieveView,
    /// `GET /v1/users`.
    Users,
}

/// How a request's attempts ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr, strum::Display)]
#[strum(serialize_all = "snake_case")]
pub enum RequestOutcome {
    /// Notion answered successfully, after `attempts` tries, with a body
    /// that decoded.
    Succeeded,
    /// Every attempt hit a rate limit or a transient failure.
    Exhausted,
    /// The failure is final, so it was not retried; this includes a
    /// successful answer whose body did not decode.
    NotRetryable,
}

impl NotionRead {
    /// The endpoint this read calls.
    pub fn endpoint(&self) -> NotionEndpoint {
        match self {
            Self::Search(_) => NotionEndpoint::Search,
            Self::Page(_) => NotionEndpoint::Page,
            Self::PageMarkdown(_) => NotionEndpoint::PageMarkdown,
            Self::PageProperty { .. } => NotionEndpoint::PageProperty,
            Self::DataSource(_) => NotionEndpoint::DataSource,
            Self::QueryDataSource { .. } => NotionEndpoint::QueryDataSource,
            Self::Database(_) => NotionEndpoint::Database,
            Self::ListViews { .. } => NotionEndpoint::ListViews,
            Self::RetrieveView(_) => NotionEndpoint::RetrieveView,
            Self::Users { .. } => NotionEndpoint::Users,
        }
    }

    /// The HTTP method Notion's API takes this read with.
    pub fn method(&self) -> Method {
        match self {
            Self::Search(_) | Self::QueryDataSource { .. } => Method::POST,
            Self::Page(_)
            | Self::PageMarkdown(_)
            | Self::PageProperty { .. }
            | Self::DataSource(_)
            | Self::Database(_)
            | Self::ListViews { .. }
            | Self::RetrieveView(_)
            | Self::Users { .. } => Method::GET,
        }
    }

    /// The path and query, such as `/v1/search`.
    pub fn path_and_query(&self) -> String {
        match self {
            Self::Search(_) => "/v1/search".to_owned(),
            Self::Page(id) => format!("/v1/pages/{id}"),
            Self::PageMarkdown(id) => format!("/v1/pages/{id}/markdown"),
            Self::PageProperty {
                page,
                property,
                cursor,
            } => with_cursor(
                format!("/v1/pages/{page}/properties/{property}?page_size={PAGE_SIZE}"),
                cursor,
            ),
            Self::DataSource(id) => format!("/v1/data_sources/{id}"),
            Self::QueryDataSource { id, .. } => format!("/v1/data_sources/{id}/query"),
            Self::Database(id) => format!("/v1/databases/{id}"),
            Self::ListViews { scope, cursor } => {
                let query = match scope {
                    ViewScope::Database(id) => format!("database_id={id}"),
                    ViewScope::DataSource(id) => format!("data_source_id={id}"),
                };
                with_cursor(format!("/v1/views?{query}&page_size={PAGE_SIZE}"), cursor)
            }
            Self::RetrieveView(id) => format!("/v1/views/{id}"),
            Self::Users { cursor } => {
                with_cursor(format!("/v1/users?page_size={PAGE_SIZE}"), cursor)
            }
        }
    }

    /// The JSON body, for the reads that take one.
    pub fn body(&self) -> Option<&serde_json::Value> {
        match self {
            Self::Search(body) | Self::QueryDataSource { body, .. } => Some(body),
            Self::Page(_)
            | Self::PageMarkdown(_)
            | Self::PageProperty { .. }
            | Self::DataSource(_)
            | Self::Database(_)
            | Self::ListViews { .. }
            | Self::RetrieveView(_)
            | Self::Users { .. } => None,
        }
    }
}

fn with_cursor(mut path: String, cursor: &Option<String>) -> String {
    if let Some(cursor) = cursor {
        path.push_str(&format!("&start_cursor={}", urlencoding::encode(cursor)));
    }
    path
}

/// Notion's answer to one request, whatever its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportResponse {
    /// The HTTP status.
    pub status: StatusCode,
    /// How long Notion asked callers to wait, from `Retry-After`.
    pub retry_after: Option<Duration>,
    /// The response body.
    pub body: String,
}

/// Carries one request to Notion's REST API with the connection's
/// credentials.
pub trait NotionTransport: Send + Sync + 'static {
    /// Send `read`. A non-2xx answer is a response; only a request that did
    /// not complete is an error, and it should be [`NotionError::Transport`]
    /// to be retried.
    fn send(
        &self,
        read: &NotionRead,
    ) -> impl Future<Output = Result<TransportResponse, NotionError>> + Send;
}

/// Spaces requests on one Notion connection, shared by every client of that
/// connection so concurrent imports together stay under the rate limit.
#[derive(Debug)]
pub struct RequestPacer {
    interval: Duration,
    state: Mutex<PacerState>,
}

#[derive(Debug)]
struct PacerState {
    /// The next free turn.
    next: Instant,
    /// No request goes before this, whenever it took its turn.
    held_until: Instant,
    /// When the last request went, so one woken late still waits an
    /// interval after it.
    last_sent: Option<Instant>,
}

impl RequestPacer {
    /// A pacer letting one request through every `interval`.
    pub fn new(interval: Duration) -> Self {
        let now = Instant::now();
        Self {
            interval,
            state: Mutex::new(PacerState {
                next: now,
                held_until: now,
                last_sent: None,
            }),
        }
    }

    /// Wait for this request's turn. A hold Notion asks for while a request
    /// waits holds it too. Whether it goes is decided when it wakes, under
    /// the lock: it goes only past any hold and an interval after the last
    /// request that went, so requests woken late never go together.
    pub(crate) async fn wait(&self) {
        let mut slot = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let slot = state.next.max(state.held_until).max(Instant::now());
            state.next = slot + self.interval;
            slot
        };
        loop {
            tokio::time::sleep_until(slot).await;
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = Instant::now();
            let ready_at = state.held_until.max(
                state
                    .last_sent
                    .map_or(now, |last_sent| last_sent + self.interval),
            );
            if now >= ready_at {
                state.last_sent = Some(now);
                return;
            }
            slot = ready_at;
        }
    }

    /// Hold every request for `delay`, as Notion asked, including those
    /// already waiting for their turn.
    pub(crate) fn hold(&self, delay: Duration) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let until = Instant::now() + delay;
        state.held_until = state.held_until.max(until);
        state.next = state.next.max(until);
    }

    /// Whether nothing holds the connection now, so forgetting the pacer
    /// loses nothing.
    pub(crate) fn idle(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        state.held_until <= now && state.next <= now
    }
}

/// A [`NotionApi`] speaking Notion's REST API through a [`NotionTransport`].
///
/// Requests wait their turn on the shared [`RequestPacer`]; rate limits
/// (429) and transient failures (5xx, 529, incomplete requests) are retried
/// with backoff and jitter, honouring `Retry-After` for every request on the
/// connection.
pub struct NotionRestClient<Transport> {
    transport: Transport,
    pacer: Arc<RequestPacer>,
}

impl<Transport: NotionTransport> NotionRestClient<Transport> {
    /// A client sending through `transport`, paced by `pacer`.
    pub fn new(transport: Transport, pacer: Arc<RequestPacer>) -> Self {
        Self { transport, pacer }
    }

    // `err` records the content-free `Display` as an ERROR event, which marks
    // the exported span as failed. Decoding happens inside the span, so a 200
    // whose body is not the expected shape is a failed request too.
    #[tracing::instrument(
        name = "notion.request",
        skip_all,
        err,
        fields(
            endpoint = <&'static str>::from(read.endpoint()),
            method = %read.method(),
            attempts = tracing::field::Empty,
            status = tracing::field::Empty,
            outcome = tracing::field::Empty,
            error_class = tracing::field::Empty,
            transport_class = tracing::field::Empty,
        )
    )]
    async fn request<Body: DeserializeOwned>(&self, read: NotionRead) -> Result<Body, NotionError> {
        let (sent, mut attempts) = self.attempt(&read).await;
        let result = sent.and_then(|text| {
            serde_json::from_str(&text).map_err(|error| {
                attempts.outcome = RequestOutcome::NotRetryable;
                NotionError::Decode(format!(
                    "{}: {}",
                    <&'static str>::from(read.endpoint()),
                    serde_class(&error)
                ))
            })
        });
        let span = tracing::Span::current();
        span.record("attempts", attempts.count);
        if let Some(status) = attempts.status {
            span.record("status", status);
        }
        span.record("outcome", <&'static str>::from(attempts.outcome));
        if let Err(error) = &result {
            let error_class = <&'static str>::from(error.class());
            let transport_class = error.transport_class().map(<&'static str>::from);
            span.record("error_class", error_class);
            if let Some(class) = transport_class {
                span.record("transport_class", class);
            }
            tracing::warn!(
                endpoint = <&'static str>::from(read.endpoint()),
                attempts = attempts.count,
                status = attempts.status,
                outcome = <&'static str>::from(attempts.outcome),
                error_class,
                transport_class,
                "Notion request failed"
            );
        }
        result
    }

    /// Send `read` until it succeeds, fails for good, or runs out of attempts.
    async fn attempt(&self, read: &NotionRead) -> (Result<String, NotionError>, Attempts) {
        let mut attempts = Attempts {
            count: 0,
            status: None,
            outcome: RequestOutcome::NotRetryable,
        };
        loop {
            attempts.count += 1;
            self.pacer.wait().await;
            let (error, retry_after) = match self.transport.send(read).await {
                Ok(response) => {
                    attempts.status = Some(response.status.as_u16());
                    if response.status.is_success() {
                        attempts.outcome = RequestOutcome::Succeeded;
                        return (Ok(response.body), attempts);
                    }
                    match failure(response) {
                        Failure::Final(error) => return (Err(error), attempts),
                        Failure::Transient { error, retry_after } => (error, retry_after),
                    }
                }
                Err(error @ NotionError::Transport { .. }) => {
                    attempts.status = None;
                    (error, None)
                }
                Err(error) => return (Err(error), attempts),
            };
            if attempts.count >= MAX_ATTEMPTS {
                attempts.outcome = RequestOutcome::Exhausted;
                // The connection stays held for the wait Notion asked for, so
                // the next request on it, whoever sends it, waits too.
                if let Some(delay) = retry_after {
                    self.pacer.hold(delay);
                }
                return (Err(error), attempts);
            }
            tracing::debug!(
                attempt = attempts.count,
                status = attempts.status,
                error_class = <&'static str>::from(error.class()),
                transport_class = error.transport_class().map(<&'static str>::from),
                "retrying Notion request"
            );
            match retry_after {
                Some(delay) => self.pacer.hold(delay),
                None => tokio::time::sleep(backoff(attempts.count)).await,
            }
        }
    }

    /// `page` with every truncated reference list fetched in full.
    async fn complete(&self, mut page: WirePage) -> Result<NotionPage, NotionError> {
        for property in page.properties.values_mut() {
            if !property.value.truncated() {
                continue;
            }
            let Some(kind) = property.value.reference_kind() else {
                continue;
            };
            let references = self.all_references(&page.id, &property.id, kind).await?;
            property.value = match kind {
                ReferenceKind::People => WireValue::People {
                    people: references,
                    has_more: false,
                },
                ReferenceKind::Relation => WireValue::Relation {
                    relation: references,
                    has_more: false,
                },
            };
        }
        Ok(page.into_page())
    }

    async fn all_references(
        &self,
        page: &NotionId,
        property: &str,
        kind: ReferenceKind,
    ) -> Result<Vec<wire::WireReference>, NotionError> {
        let mut references = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen_cursors: HashSet<String> = HashSet::new();
        for _ in 0..REFERENCE_PAGES {
            let listed = self
                .references_page(page, property, kind, cursor.take())
                .await?;
            references.extend(
                listed
                    .results
                    .into_iter()
                    .map(|id| wire::WireReference { id }),
            );
            match listed.next_cursor {
                Some(next) => cursor = Some(followed("page_property", &mut seen_cursors, next)?),
                None => return Ok(references),
            }
        }
        Err(NotionError::Decode(format!(
            "page_property: more than {REFERENCE_PAGES} pages of references"
        )))
    }

    /// One page of a property's references, every one of `kind`.
    async fn references_page(
        &self,
        page: &NotionId,
        property: &str,
        kind: ReferenceKind,
        cursor: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        let read = NotionRead::PageProperty {
            page: page.clone(),
            property: property.to_owned(),
            cursor,
        };
        let endpoint = <&'static str>::from(read.endpoint());
        let list: WireList = self.request(read).await?;
        let mut results = Vec::with_capacity(list.results.len());
        for item in &list.results {
            let item = WirePropertyItem::deserialize(item).map_err(|error| {
                NotionError::Decode(format!("{endpoint}: {}", serde_class(&error)))
            })?;
            let id = item.reference(kind).ok_or_else(|| {
                NotionError::Decode(format!("{endpoint}: an item of another kind"))
            })?;
            results.push(id);
        }
        Ok(Paged {
            results,
            next_cursor: list.next(endpoint)?,
        })
    }

    /// A query page's rows, and how many of its items could not be read as
    /// rows: partial or unexpected page objects, and rows whose cut-off
    /// references Notion would not list (a row deleted meanwhile, or an
    /// unreadable listing). With `hydrate` off, cut-off references stay
    /// cut off and are listed for the caller instead.
    async fn pages(
        &self,
        list: &WireList,
        hydrate: bool,
    ) -> Result<(Vec<NotionPage>, usize, Vec<CutReferences>), NotionError> {
        let mut pages = Vec::with_capacity(list.results.len());
        let mut unread = 0;
        let mut cut = Vec::new();
        for item in &list.results {
            let page = match WireObject::deserialize(item) {
                Ok(WireObject::Page(page)) => page,
                // Child data sources of a wiki are not rows.
                Ok(WireObject::DataSource(_)) => continue,
                Ok(WireObject::Other) => {
                    unread += 1;
                    skip(item, None);
                    continue;
                }
                Err(error) => {
                    unread += 1;
                    skip(item, Some(&error));
                    continue;
                }
            };
            if !hydrate {
                cut.extend(page.properties.iter().filter_map(|(name, property)| {
                    let kind = property.value.reference_kind()?;
                    property.value.truncated().then(|| CutReferences {
                        page: page.id.clone(),
                        property_id: property.id.clone(),
                        property: name.clone(),
                        kind,
                    })
                }));
                pages.push(page.into_page());
                continue;
            }
            let id = page.id.clone();
            match self.complete(page).await {
                Ok(page) => pages.push(page),
                Err(error @ (NotionError::NotFound | NotionError::Decode(_))) => {
                    unread += 1;
                    tracing::warn!(
                        page = %id,
                        error_class = <&'static str>::from(error.class()),
                        "skipping a Notion row whose references could not be read"
                    );
                }
                Err(error) => return Err(error),
            }
        }
        Ok((pages, unread, cut))
    }

    /// One page of a data source's rows; see
    /// [`NotionApi::query_data_source`] and [`NotionApi::query_rows`].
    async fn query(
        &self,
        id: &NotionId,
        cursor: Option<String>,
        hydrate: bool,
    ) -> Result<RowsPage, NotionError> {
        let cursor = match cursor {
            Some(cursor) => serde_json::from_str::<QueryCursor>(&cursor).map_err(|error| {
                NotionError::Decode(format!("query cursor: {}", serde_class(&error)))
            })?,
            None => QueryCursor::default(),
        };
        let mut body = serde_json::json!({
            "page_size": PAGE_SIZE,
            "sorts": [{"timestamp": "created_time", "direction": "ascending"}],
        });
        if let Some(after) = cursor.created_on_or_after {
            body["filter"] = serde_json::json!({
                "timestamp": "created_time",
                "created_time": {"on_or_after": after.to_rfc3339_opts(SecondsFormat::Millis, true)},
            });
        }
        if let Some(start) = &cursor.start_cursor {
            body["start_cursor"] = serde_json::Value::String(start.clone());
        }
        let list: WireList = self
            .request(NotionRead::QueryDataSource {
                id: id.clone(),
                body,
            })
            .await?;
        let (rows, unread, cut) = self.pages(&list, hydrate).await?;

        let next = match list.next("query_data_source")? {
            Some(start) => QueryCursor {
                start_cursor: Some(start),
                created_on_or_after: cursor.created_on_or_after,
            }
            .resume()?,
            None if list.incomplete() => match rows.last() {
                Some(last) if Some(last.created) != cursor.created_on_or_after => QueryCursor {
                    start_cursor: None,
                    created_on_or_after: Some(last.created),
                }
                .resume()?,
                _ => {
                    tracing::warn!(data_source = %id, "query stopped at Notion's cap without progress; rows are missing");
                    RowsNext::Truncated
                }
            },
            None => RowsNext::End,
        };
        Ok(RowsPage {
            rows,
            next,
            unread,
            cut,
        })
    }
}

impl<Transport: NotionTransport> NotionApi for NotionRestClient<Transport> {
    async fn search(
        &self,
        object: SearchObject,
        cursor: Option<String>,
    ) -> Result<Paged<SearchHit>, NotionError> {
        let value = match object {
            SearchObject::Page => "page",
            SearchObject::DataSource => "data_source",
        };
        let mut body = serde_json::json!({
            "filter": {"property": "object", "value": value},
            "sort": {"timestamp": "last_edited_time", "direction": "descending"},
            "page_size": PAGE_SIZE,
        });
        if let Some(cursor) = cursor {
            body["start_cursor"] = serde_json::Value::String(cursor);
        }
        let list: WireList = self.request(NotionRead::Search(body)).await?;
        let mut results = Vec::with_capacity(list.results.len());
        for item in &list.results {
            match WireObject::deserialize(item) {
                Ok(WireObject::Page(page)) => results.push(SearchHit::Page(page.into_page())),
                Ok(WireObject::DataSource(source)) => match source.into_data_source() {
                    Ok(source) => results.push(SearchHit::DataSource(source)),
                    Err(_) => skip(item, None),
                },
                Ok(WireObject::Other) => {}
                Err(error) => skip(item, Some(&error)),
            }
        }
        Ok(Paged {
            results,
            next_cursor: list.next("search")?,
        })
    }

    async fn page(&self, id: &NotionId) -> Result<NotionPage, NotionError> {
        let page: WirePage = self.request(NotionRead::Page(id.clone())).await?;
        self.complete(page).await
    }

    async fn page_markdown(&self, id: &NotionId) -> Result<PageMarkdown, NotionError> {
        let markdown: WireMarkdown = self.request(NotionRead::PageMarkdown(id.clone())).await?;
        Ok(PageMarkdown {
            markdown: markdown.markdown,
            unknown_block_ids: markdown.unknown_block_ids,
        })
    }

    async fn data_source(&self, id: &NotionId) -> Result<NotionDataSource, NotionError> {
        let read = NotionRead::DataSource(id.clone());
        let source: WireDataSource = self.request(read.clone()).await?;
        source
            .into_data_source()
            .map_err(|_| NotionError::Decode(format!("{}: unreadable schema", read.endpoint())))
    }

    async fn database_sources(&self, database: &NotionId) -> Result<Vec<NotionId>, NotionError> {
        let database: WireDatabase = self.request(NotionRead::Database(database.clone())).await?;
        Ok(database
            .data_sources
            .into_iter()
            .map(|source| source.id)
            .collect())
    }

    async fn list_views(
        &self,
        scope: &ViewScope,
        cursor: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        let list: ViewList = self
            .request(NotionRead::ListViews {
                scope: scope.clone(),
                cursor,
            })
            .await?;
        let incomplete = list.request_status.as_ref().is_some_and(|status| {
            status.get("type").and_then(serde_json::Value::as_str) != Some("complete")
        });
        if incomplete || (list.has_more && list.next_cursor.is_none()) {
            return Err(NotionError::IncompleteViewList);
        }
        Ok(Paged {
            results: list.results.into_iter().map(|view| view.id).collect(),
            next_cursor: list.next_cursor.filter(|_| list.has_more),
        })
    }

    async fn retrieve_view(&self, id: &NotionId) -> Result<NotionView, NotionError> {
        self.request(NotionRead::RetrieveView(id.clone())).await
    }

    /// Rows oldest first. Notion caps one query at 10,000 rows; past the cap
    /// the cursor restarts the query from the last row's creation time, so
    /// rows created in that same instant come again and callers draining the
    /// query de-duplicate by id. A cap that makes no progress (more rows
    /// created in one instant than the cap) truncates the query.
    async fn query_data_source(
        &self,
        id: &NotionId,
        cursor: Option<String>,
    ) -> Result<RowsPage, NotionError> {
        self.query(id, cursor, true).await
    }

    async fn query_rows(
        &self,
        id: &NotionId,
        cursor: Option<String>,
    ) -> Result<RowsPage, NotionError> {
        self.query(id, cursor, false).await
    }

    async fn page_references(
        &self,
        page: &NotionId,
        property_id: &str,
        kind: ReferenceKind,
        cursor: Option<String>,
    ) -> Result<Paged<NotionId>, NotionError> {
        self.references_page(page, property_id, kind, cursor).await
    }

    async fn users(&self, cursor: Option<String>) -> Result<Paged<NotionUser>, NotionError> {
        // Listing members needs a capability the connection may lack; that
        // stays `Forbidden`, which callers keep apart from an empty list.
        let list: WireList = self.request(NotionRead::Users { cursor }).await?;
        let mut results = Vec::with_capacity(list.results.len());
        for item in &list.results {
            match WireUser::deserialize(item) {
                Ok(user) => results.extend(user.into_user()),
                Err(error) => skip(item, Some(&error)),
            }
        }
        Ok(Paged {
            results,
            next_cursor: list.next("users")?,
        })
    }
}

/// Where a data source query resumes: Notion's own cursor, within the
/// created-time window that restarts a query past Notion's result cap.
#[derive(Debug, Default, Serialize, Deserialize)]
struct QueryCursor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_cursor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_on_or_after: Option<DateTime<Utc>>,
}

impl QueryCursor {
    /// More rows, from this cursor.
    fn resume(&self) -> Result<RowsNext, NotionError> {
        let cursor = serde_json::to_string(self)
            .map_err(|error| NotionError::Decode(format!("query cursor: {error}")))?;
        Ok(RowsNext::More { cursor })
    }
}

/// What a request's attempts came to, recorded once on its span.
struct Attempts {
    count: u8,
    /// The last HTTP status, or `None` when the last attempt got no answer.
    status: Option<u16>,
    outcome: RequestOutcome,
}

enum Failure {
    Transient {
        error: NotionError,
        retry_after: Option<Duration>,
    },
    Final(NotionError),
}

fn failure(response: TransportResponse) -> Failure {
    let wire = serde_json::from_str::<WireError>(&response.body).ok();
    // Notion answers every error as `{"object":"error", ...}`; a body
    // without that shape came from the proxy in front of it.
    let from_notion = wire
        .as_ref()
        .is_some_and(|error| error.object.as_deref() == Some("error"));
    let (code, additional) = match wire {
        Some(error) => (error.code, error.additional_data),
        None => (None, None),
    };
    let reason = additional
        .as_ref()
        .and_then(|data| data.rate_limit_reason.as_deref());
    // Notion repeats `Retry-After` in the body for clients without headers.
    let retry_after = response.retry_after.or_else(|| {
        additional
            .as_ref()
            .and_then(|data| data.retry_after.as_deref())
            .and_then(|seconds| seconds.trim().parse::<u64>().ok())
            .map(Duration::from_secs)
    });
    match (response.status, code.as_deref()) {
        // A connection Notion blocked: retrying won't help.
        (StatusCode::TOO_MANY_REQUESTS, _) if reason == Some(REQUEST_BLOCKED) => {
            Failure::Final(upstream(response))
        }
        (StatusCode::TOO_MANY_REQUESTS, _) | (_, Some("rate_limited")) => Failure::Transient {
            error: NotionError::RateLimited { retry_after },
            retry_after,
        },
        // Notion's overloaded status, outside the standard set: Notion asks
        // clients to back off from it as from a rate limit.
        (status, _) if status.as_u16() == 529 => Failure::Transient {
            error: NotionError::RateLimited { retry_after },
            retry_after,
        },
        (
            StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT,
            _,
        ) => Failure::Transient {
            retry_after,
            error: upstream(response),
        },
        // Notion's answer to a revoked or expired token
        // (https://developers.notion.com/reference/status-codes).
        (StatusCode::UNAUTHORIZED, _) | (_, Some("unauthorized")) => {
            Failure::Final(NotionError::AccessLost)
        }
        (StatusCode::NOT_FOUND, _) if !from_notion => {
            Failure::Final(NotionError::ConnectionUnavailable)
        }
        (StatusCode::NOT_FOUND, _) | (_, Some("object_not_found")) => {
            Failure::Final(NotionError::NotFound)
        }
        (StatusCode::FORBIDDEN, _) | (_, Some("restricted_resource")) => {
            Failure::Final(NotionError::Forbidden)
        }
        _ => Failure::Final(upstream(response)),
    }
}

fn upstream(response: TransportResponse) -> NotionError {
    // Notion explains itself in `message`; keep that rather than the JSON
    // around it, which is no use to a reader.
    let explained = serde_json::from_str::<WireError>(&response.body)
        .ok()
        .and_then(|error| error.message)
        .filter(|message| !message.trim().is_empty());
    let body = explained.unwrap_or(response.body);
    NotionError::Upstream {
        status: response.status.as_u16(),
        body: body.chars().take(ERROR_BODY_CHARS).collect(),
    }
}

/// The delay before attempt `attempt + 1`: exponential, capped, jittered.
fn backoff(attempt: u8) -> Duration {
    let exponential = BASE_BACKOFF.saturating_mul(1 << u32::from(attempt.saturating_sub(1)));
    let jitter = Duration::from_millis(rand::rng().random_range(0..=MAX_JITTER_MILLIS));
    exponential.min(MAX_BACKOFF) + jitter
}

/// A serde error's class, without the text it may quote from the response.
fn serde_class(error: &serde_json::Error) -> &'static str {
    match error.classify() {
        serde_json::error::Category::Io => "io",
        serde_json::error::Category::Syntax => "syntax",
        serde_json::error::Category::Data => "data",
        serde_json::error::Category::Eof => "eof",
    }
}

/// `next` as the cursor to follow, unless the listing already gave it: a
/// repeated cursor would page forever.
fn followed(
    endpoint: &str,
    seen: &mut HashSet<String>,
    next: String,
) -> Result<String, NotionError> {
    if seen.insert(next.clone()) {
        Ok(next)
    } else {
        Err(NotionError::Decode(format!("{endpoint}: repeated cursor")))
    }
}

/// What an object the client could not read said it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum SkippedKind {
    Page,
    DataSource,
    User,
    PropertyItem,
    /// A kind this client does not know.
    Other,
    /// No `object` at all.
    Missing,
}

/// An unreadable object's id, when it parses as one, and its kind: never
/// its raw strings, which need not be either.
fn skipped(item: &serde_json::Value) -> (Option<NotionId>, SkippedKind) {
    let id = item
        .get("id")
        .and_then(serde_json::Value::as_str)
        .and_then(NotionId::parse);
    let kind = match item.get("object").and_then(serde_json::Value::as_str) {
        None => SkippedKind::Missing,
        Some("page") => SkippedKind::Page,
        Some("data_source") => SkippedKind::DataSource,
        Some("user") => SkippedKind::User,
        Some("property_item") => SkippedKind::PropertyItem,
        Some(_) => SkippedKind::Other,
    };
    (id, kind)
}

/// Log an object the client cannot read: its id and the error's class, never
/// the error's text, which can quote the object's content.
fn skip(item: &serde_json::Value, error: Option<&serde_json::Error>) {
    let (id, kind) = skipped(item);
    tracing::warn!(
        id = id.as_ref().map(NotionId::as_str),
        object = <&'static str>::from(kind),
        error_class = error.map(serde_class),
        "skipping a Notion object the importer cannot read"
    );
}

#[cfg(test)]
mod test;

// View lists require their result array and pagination flag. The shared
// search decoder deliberately tolerates omitted fields, which would turn a
// malformed view response into an apparently empty set of saved presets.
#[derive(Deserialize)]
struct ViewList {
    pub results: Vec<ViewReference>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub request_status: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ViewReference {
    pub id: NotionId,
}
