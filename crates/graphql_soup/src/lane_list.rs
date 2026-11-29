//! Stream-scoped ordered lists for the Soup lanes of a sync stream.
//!
//! A lane of the streamed cache sync pages through everything a filter
//! matches. Paged like any other Soup query, every page finds again which of
//! the user's items match, in order, below its cursor, so a lane costs
//! O(n²/limit) in the database. With [`SoupLaneLists`] in the request data
//! (one per stream), a lane is fetched many pages per statement, and each page
//! is the next slice of what was fetched with the cursor a normal page would
//! carry, so a page's variables still mean what they say: the same request
//! without the list returns the same page, read at most
//! [`ITEM_LIST_MAX_AGE`] later.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use async_graphql::Context;
use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use futures::future::BoxFuture;
use item_filters::ast::EntityFilterAst;
use models_pagination::{
    CursorVal, Identify, PaginateOn as _, PaginatedOpaqueCursor, SimpleSortMethod, SortOn,
    TypeEraseCursor as _,
};
use models_soup::item::SoupItem;
use soup::domain::{
    models::{SoupErr, SoupProjectionHydration, SoupQuery, SoupRequest, SoupSortDirection},
    ports::{SoupOutput, SoupService},
};

use tokio::time::Instant;
use tracing::{Instrument as _, field::Empty};

use crate::inputs::decode_simple_cursor;

#[cfg(test)]
mod test;

/// Most items fetched per statement for a lane that selects only ids. Soup
/// returns them expanded, which the list holds until they are served, and
/// a statement's cost is a fixed scan of the user's items plus a lookup per
/// row: at this size the fixed part is still about half of a statement
/// (about a second for 250,000 documents), its sort stays in memory, and the
/// list holds a quarter of what the largest Soup page (65,535) would.
const ID_CHUNK: u16 = 16_384;

/// Most items fetched per statement for a lane that selects its items'
/// fields. A statement finds the user's matching items once however many it
/// returns, so more per statement costs the database less; a stream holds up
/// to this many items while it waits for its turn, which is what bounds it.
const ITEM_CHUNK: u16 = 5_000;

/// A lane's first statement fetches one page, as paging would, and each
/// statement that took less than this lets the next fetch
/// [`CHUNK_GROWTH`] times as many, up to the lane's most. So a lane whose
/// statements are slow for this user keeps statements a page can run within
/// its timeout, and makes progress where one large statement would time out
/// every stream.
const CHUNK_GROWS_UNDER: Duration = Duration::from_secs(2);
/// How many times as many items a quick statement lets the next fetch.
const CHUNK_GROWTH: u16 = 4;

/// How long fetched items are served. A stream that waits for its turns sends
/// a lane's pages over minutes, and a page must not put fields into the cache
/// that changed long before it was sent; past this age the lane is read again
/// from where its pages got to. Ids are served whatever their age: they carry
/// no fields.
const ITEM_LIST_MAX_AGE: Duration = Duration::from_secs(30);

/// The error for a lane list page whose query is not a timestamp sort.
const NEEDS_TIMESTAMP_SORT: &str = "a Soup lane list needs a timestamp sort";

/// What a lane's pages select of their items, which decides how its list is
/// fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListedFields {
    /// Only `__typename` and `id`.
    Ids,
    /// Anything else: items come with their cache projection facts.
    Items,
}

impl ListedFields {
    /// The `sync.fields` span value.
    fn as_str(self) -> &'static str {
        match self {
            Self::Ids => "ids",
            Self::Items => "items",
        }
    }

    /// Items fetched per statement.
    fn chunk(self) -> u16 {
        match self {
            Self::Ids => ID_CHUNK,
            Self::Items => ITEM_CHUNK,
        }
    }
}

/// Ordered lists of the Soup lanes of one sync stream. Lanes run one after
/// another, so it holds the current lane's list only; a page that does not
/// continue it starts a new one.
#[derive(Clone, Default)]
pub struct SoupLaneLists {
    /// The current lane's list, taken out while a page is built.
    list: Arc<Mutex<Option<LaneList>>>,
    /// Whether the last page served came from what was already fetched,
    /// without a statement; `None` once read, or before any page.
    listed: Arc<Mutex<Option<bool>>>,
    /// How much more of its lane the stream sends after the next page, set
    /// before each page.
    room: Arc<Mutex<LaneRoom>>,
}

/// How much more of a lane a stream sends at most, the page about to run
/// included, so a list fetches no more than can be served. `None` is no
/// limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LaneRoom {
    /// Items before the lane reaches its most.
    pub items: Option<u32>,
    /// Pages before the stream reaches its most.
    pub pages: Option<u32>,
}

impl LaneRoom {
    /// The most items worth fetching for pages of `limit`.
    fn items_for(self, limit: u16) -> u16 {
        let pages = self
            .pages
            .map(|pages| pages.saturating_mul(u32::from(limit)));
        [self.items, pages]
            .into_iter()
            .flatten()
            .min()
            .map_or(u16::MAX, |items| u16::try_from(items).unwrap_or(u16::MAX))
    }
}

/// What is fetched and not yet served of one lane.
struct LaneList {
    /// The cursor the next page continues from.
    next_cursor: String,
    /// The order the list is fetched in.
    direction: SoupSortDirection,
    /// The timestamp sort every page's cursor carries.
    sort: SimpleSortMethod,
    /// The filter every page's cursor carries, as the request gave it.
    filter: EntityFilterAst,
    /// What the lane's pages select.
    fields: ListedFields,
    /// Items fetched and not yet served, in page order.
    remaining: VecDeque<ListedItem>,
    /// The list was read again because its items aged out.
    reread: bool,
    /// Items the next statement asks for.
    chunk: u16,
    /// The most a statement of this list asks for: the lane's most, halved
    /// each time the list is read again.
    max_chunk: u16,
    /// Where the next statement continues; `None` once the lane is fetched to
    /// its end.
    rest: Option<SoupQuery<EntityFilterAst>>,
}

/// A listed item, identified and sorted as the Soup service pages it, with
/// when its statement fetched it.
struct ListedItem {
    /// The item, as its statement hydrated it.
    item: SoupProjectionHydration,
    /// When its statement returned.
    fetched_at: Instant,
}

impl Identify for ListedItem {
    type Id = String;

    fn id(&self) -> Self::Id {
        self.item.item.entity().entity_id.to_string()
    }
}

impl SortOn<SimpleSortMethod> for ListedItem {
    fn sort_on(sort: SimpleSortMethod) -> impl FnMut(&Self) -> CursorVal<SimpleSortMethod> {
        let mut sort_item = SoupItem::sort_on(sort);
        move |listed| sort_item(&listed.item.item)
    }
}

/// Whether the `soup` field selects nothing of its items but `__typename`
/// and `id`.
pub(crate) fn selects_ids_only(ctx: &Context<'_>) -> bool {
    let items = ctx.look_ahead().field("items").selection_fields();
    !items.is_empty()
        && items.iter().all(|items| {
            let mut fields = items.selection_set().peekable();
            fields.peek().is_some()
                && fields.all(|field| matches!(field.name(), "__typename" | "id"))
        })
}

impl SoupLaneLists {
    /// The page `request` asks for, served from the lane's list. Starts the
    /// list (from where `request` starts) unless `continuation` is the cursor
    /// the previous page of the list returned, and fetches more of the lane
    /// when the list holds less than the page.
    ///
    /// Boxed here, not in the caller: unoptimized builds give every future a
    /// caller builds its own slot in the caller's poll frame, and this one
    /// holds a whole Soup service call, which overflows a worker's stack
    /// when it sits next to the resolver's other Soup calls.
    pub(crate) fn page<'a, S: SoupService>(
        &'a self,
        service: &'a S,
        request: SoupRequest<EntityFilterAst>,
        fields: ListedFields,
        continuation: Option<&'a str>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> BoxFuture<'a, async_graphql::Result<PaginatedOpaqueCursor<SoupProjectionHydration>>> {
        Box::pin(self.page_inner(service, request, fields, continuation, team_receipt))
    }

    /// [`Self::page`], before it is boxed.
    async fn page_inner<S: SoupService>(
        &self,
        service: &S,
        request: SoupRequest<EntityFilterAst>,
        fields: ListedFields,
        continuation: Option<&str>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> async_graphql::Result<PaginatedOpaqueCursor<SoupProjectionHydration>> {
        let Some((sort, filter)) = request.cursor.simple_sort() else {
            return Err(async_graphql::Error::new(NEEDS_TIMESTAMP_SORT));
        };
        let (sort, filter) = (sort, filter.clone());
        let limit = request.limit.max(1);
        let room = std::mem::take(&mut *lock(&self.room)).items_for(limit);
        let SoupRequest {
            soup_type,
            cursor,
            sort_direction,
            user,
            email_preview_view,
            link_ids,
            ..
        } = request;
        // Taken out while the page is built: a list is left behind only by a
        // page that has a next one.
        let continued = self.lock_list().take().filter(|list| {
            continuation == Some(list.next_cursor.as_str())
                && list.direction == sort_direction
                && list.fields == fields
        });
        let mut list = match continued {
            Some(mut list) => {
                if list.is_outdated() {
                    list.read_again_from(cursor, limit);
                }
                list
            }
            None => LaneList {
                next_cursor: String::new(),
                direction: sort_direction,
                sort,
                filter,
                fields,
                remaining: VecDeque::new(),
                reread: false,
                chunk: limit.min(fields.chunk()),
                max_chunk: fields.chunk(),
                rest: Some(cursor),
            },
        };

        let mut statements = 0_u32;
        while list.remaining.len() < usize::from(limit)
            && let Some(cursor) = list.rest.take()
        {
            let chunk = SoupRequest {
                soup_type,
                // No more than the stream can serve, and never less than the
                // page: a page is one statement at most.
                limit: list.chunk.min(room).max(limit),
                cursor,
                sort_direction,
                user: user.clone(),
                email_preview_view: email_preview_view.clone(),
                link_ids: link_ids.clone(),
            };
            statements = statements.saturating_add(1);
            let span = tracing::info_span!(
                "soup.lane_list.fetch",
                "sync.fields" = fields.as_str(),
                "sync.chunk" = i64::from(chunk.limit),
                "sync.reread" = list.reread,
                "sync.fetched" = Empty,
            );
            let started = Instant::now();
            let output = soup_chunk(service, chunk, fields, team_receipt.clone())
                .instrument(span.clone())
                .await?;
            let fetched_at = Instant::now();
            if fetched_at.duration_since(started) < CHUNK_GROWS_UNDER {
                list.chunk = list.chunk.saturating_mul(CHUNK_GROWTH).min(list.max_chunk);
            }
            let Some(fetched) = output.into_simple() else {
                return Err(async_graphql::Error::new(NEEDS_TIMESTAMP_SORT));
            };
            span.record(
                "sync.fetched",
                i64::try_from(fetched.items.len()).unwrap_or(i64::MAX),
            );
            list.remaining.extend(
                fetched
                    .items
                    .into_iter()
                    .map(|item| ListedItem { item, fetched_at }),
            );
            if let Some(next) = fetched.next_cursor {
                list.rest = Some(SoupQuery::new_cursor_simple(decode_simple_cursor(
                    next.type_erase(),
                )?));
            }
        }

        let page = list.take_page(limit);
        if page.next_cursor.is_some() {
            *self.lock_list() = Some(list);
        }
        *lock(&self.listed) = Some(statements == 0);
        Ok(page)
    }

    /// Limits what the next page's statements fetch to what the stream will
    /// still send of the lane.
    pub fn limit_next_page(&self, room: LaneRoom) {
        *lock(&self.room) = room;
    }

    /// Whether the page served since the last call came from what the list
    /// had already fetched, without a statement; `None` when no page was
    /// served from the list (a page of another kind).
    pub fn take_listed(&self) -> Option<bool> {
        lock(&self.listed).take()
    }

    /// The current lane's list.
    fn lock_list(&self) -> MutexGuard<'_, Option<LaneList>> {
        lock(&self.list)
    }
}

impl LaneList {
    /// Whether the oldest fetched item is too old to serve. Each statement
    /// stamps its own items, so items a later statement added are as old as
    /// that statement. Once the oldest is too old the whole rest is read
    /// again from the page's cursor: the fresh tail cannot be kept, because
    /// the new statement returns the rows in their order now, which need not
    /// meet the tail where the old rows ended.
    fn is_outdated(&self) -> bool {
        self.fields == ListedFields::Items
            && self
                .remaining
                .front()
                .is_some_and(|oldest| oldest.fetched_at.elapsed() >= ITEM_LIST_MAX_AGE)
    }

    /// Drops the fetched items and continues the lane from `cursor`, the
    /// request's own. This stream's pages come slowly, so its statements fetch
    /// at most half as many items as before, and never less than a page of
    /// `limit`.
    fn read_again_from(&mut self, cursor: SoupQuery<EntityFilterAst>, limit: u16) {
        self.reread = true;
        self.remaining.clear();
        self.rest = Some(cursor);
        self.max_chunk = (self.max_chunk / 2).max(limit);
        self.chunk = self.chunk.min(self.max_chunk);
    }

    /// The next `limit` items, with a cursor exactly when the page is full (as
    /// the Soup paginator does); the list is used up when it has none.
    fn take_page(&mut self, limit: u16) -> PaginatedOpaqueCursor<SoupProjectionHydration> {
        let take = usize::from(limit).min(self.remaining.len());
        let page = self
            .remaining
            .drain(..take)
            .paginate_on(usize::from(limit), self.sort)
            .filter_on(self.filter.clone())
            .into_page()
            .type_erase()
            .map(|listed| listed.item);
        if let Some(cursor) = &page.next_cursor {
            self.next_cursor.clone_from(cursor);
        }
        page
    }
}

/// The value, also after a panic elsewhere left the lock poisoned: every
/// state of it is valid.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One Soup service call for the next items of a lane, boxed so its future
/// gets no slot in the caller's poll frame (see [`SoupLaneLists::page`]).
fn soup_chunk<'a, S: SoupService>(
    service: &'a S,
    request: SoupRequest<EntityFilterAst>,
    fields: ListedFields,
    team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
) -> BoxFuture<'a, Result<SoupOutput<EntityFilterAst, SoupProjectionHydration>, SoupErr>> {
    Box::pin(async move {
        match fields {
            ListedFields::Ids => {
                Ok(service
                    .get_user_soup(request, team_receipt)
                    .await?
                    .map(|item| SoupProjectionHydration {
                        item,
                        document_server_facts: None,
                        sort_key: None,
                    }))
            }
            ListedFields::Items => {
                service
                    .get_user_soup_with_projection(request, team_receipt)
                    .await
            }
        }
    })
}
