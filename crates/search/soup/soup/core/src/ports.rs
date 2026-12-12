use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::models::grouping::{GroupByField, GroupLabels};
use crate::models::{
    AdvancedSortParams, AttentionCandidate, AttentionCandidateRequest, AttentionSoupPage,
    AttentionSoupRequest, CrmPropertyEdge, EnrichedSoupItem, GroupedSortRequest, IntoSoupReqAst,
    NotifiedEntity, NotifiedSoupRequest, SimpleSortRequest, SoupErr, SoupLaneRead,
    SoupProjectionHydration, SoupPropertiesField, SoupRequest, TouchedEntity, TouchedSoupRequest,
    grouping::ItemGroupingInfo,
};
use entity_access_core::models::{EntityAccessReceipt, MemberTeamRole};
use entity_kind::{Entity, EntityType};
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{
    Frecency, NotifiedAt, PaginatedCursor, PaginatedOpaqueCursor, SimpleSortMethod, TouchedByMe,
    TypeEraseCursor,
};
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use serde::Serialize;
use soup_types::item::SoupItem;
use uuid::Uuid;

/// The head branch captured for an agent session's linked pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentWorkingBranch {
    /// The repository of the linked pull request when the branch was captured.
    pub repository_url: String,
    /// The captured head branch, never the selected starting branch.
    pub branch: String,
}

/// Pending batched branch facts, keyed by agent session id.
pub type AgentWorkingBranchesFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<HashMap<Uuid, AgentWorkingBranch>, rootcause::Report>>
            + Send
            + 'a,
    >,
>;

/// Batched, persisted working-branch facts for already-authorized agent sessions.
///
/// Soup restricts the ids to rows on the caller's page before calling. Missing
/// captures and detached heads have no entry.
pub trait AgentWorkingBranches: Send + Sync + 'static {
    /// Fetch branch facts for `sessions` in one batch.
    fn working_branches<'a>(&'a self, sessions: &'a [Uuid]) -> AgentWorkingBranchesFuture<'a>;
}

/// Repository abstraction for loading soup items from storage.
#[cfg_attr(
    test,
    mockall::automock(
        type Err = anyhow::Error;
        type GroupedItems = std::vec::IntoIter<ItemGroupingInfo>;
    )
)]
pub trait SoupRepo: Send + Sync + 'static {
    /// Error returned by repository operations.
    type Err;
    /// Iterator returned by grouped Soup queries.
    type GroupedItems: Iterator<Item = ItemGroupingInfo> + Send;

    /// Fetch expanded soup items for a simple sorted cursor query.
    fn expanded_generic_cursor_soup<'a>(
        &self,
        req: SimpleSortRequest<'a>,
    ) -> impl Future<Output = Result<Vec<SoupItem<()>>, Self::Err>> + Send;

    /// Fetch expanded Soup items and optional document server facts from the
    /// same authorized detail rows.
    fn expanded_generic_cursor_soup_with_projection<'a>(
        &self,
        req: SimpleSortRequest<'a>,
    ) -> impl Future<Output = Result<Vec<SoupProjectionHydration>, Self::Err>> + Send;

    /// Fetch unexpanded soup items for a simple sorted cursor query.
    fn unexpanded_generic_cursor_soup<'a>(
        &self,
        req: SimpleSortRequest<'a>,
    ) -> impl Future<Output = Result<Vec<SoupItem<()>>, Self::Err>> + Send;

    /// Fetch expanded soup items for an explicit list of entity ids.
    fn expanded_soup_by_ids<'a>(
        &self,
        req: AdvancedSortParams<'a>,
    ) -> impl Future<Output = Result<Vec<SoupItem<()>>, Self::Err>> + Send;

    /// Fetch expanded Soup items by ID with optional document server facts
    /// from the same authorized detail rows.
    fn expanded_soup_by_ids_with_projection<'a>(
        &self,
        req: AdvancedSortParams<'a>,
    ) -> impl Future<Output = Result<Vec<SoupProjectionHydration>, Self::Err>> + Send;

    /// Fetch unexpanded soup items for an explicit list of entity ids.
    fn unexpanded_soup_by_ids<'a>(
        &self,
        req: AdvancedSortParams<'a>,
    ) -> impl Future<Output = Result<Vec<SoupItem<()>>, Self::Err>> + Send;

    /// Attaches properties to raw Soup items while preserving their order and
    /// count. The user id scopes which tag properties are visible (the
    /// caller's own and their team's).
    fn populate_properties<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
        items: Vec<SoupItem<()>>,
    ) -> impl Future<Output = Result<Vec<SoupItem<SoupPropertiesField>>, Self::Err>> + Send;

    /// Fetches the tag definitions visible to a user — their own plus their
    /// teams' — with options attached.
    fn caller_tag_sets<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinitionWithOptions>, Self::Err>> + Send;

    /// Fetches expanded soup items with group metadata.
    fn expanded_grouped_cursor_soup<'a>(
        &self,
        req: GroupedSortRequest<'a>,
    ) -> impl Future<Output = Result<Self::GroupedItems, Self::Err>> + Send;

    /// Fetch one page of touched-by-me candidates: entities the user has
    /// mutated (views excluded), newest own-mutation first, already gated on
    /// existence, deletion, access, and the request's entity filters.
    fn touched_soup_page<'a>(
        &self,
        req: TouchedSoupRequest<'a>,
    ) -> impl Future<Output = Result<Vec<TouchedEntity>, Self::Err>> + Send;

    /// Every entity of `entity_types` whose Companies property names one of
    /// `company_ids` or whose Contacts property names one of `contact_ids`
    /// (including database row entity-column cells when `DatabaseRow` is in
    /// `entity_types`). With `custom_task_properties` and `Task` in
    /// `entity_types`, also every task whose own custom entity-reference
    /// property names one of those records. Not authorized: each entity reaches
    /// the caller only through its own source query.
    fn crm_property_edges<'a>(
        &self,
        company_ids: &'a [uuid::Uuid],
        contact_ids: &'a [uuid::Uuid],
        entity_types: &'a [properties_types::EntityType],
        custom_task_properties: bool,
    ) -> impl Future<Output = Result<Vec<CrmPropertyEdge>, Self::Err>> + Send;

    /// Fetch one page of notified-at candidates: entities the user holds a
    /// live notification for, newest notification first, already gated on
    /// existence, deletion and access, and on the request's entity filters
    /// where soup owns the fold.
    fn notified_soup_page<'a>(
        &self,
        req: NotifiedSoupRequest<'a>,
    ) -> impl Future<Output = Result<Vec<NotifiedEntity>, Self::Err>> + Send;

    /// Fetch one page of attention feed candidates: entities with live
    /// attention or own work, newest `sort_at` first, already gated on existence,
    /// deletion and access, and on the request's entity filters where soup
    /// owns the fold.
    fn attention_soup_page<'a>(
        &self,
        req: AttentionCandidateRequest<'a>,
    ) -> impl Future<Output = Result<Vec<AttentionCandidate>, Self::Err>> + Send;

    /// Up to `limit` entities of each of `types` that the user holds an
    /// unseen notification on, and the email threads with unread mail among
    /// their `limit` newest pending mail notifications. Not gated on access
    /// or filters: read what comes back through [`Self::attention_soup_page`].
    fn attention_unread_entities<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
        types: &'a [EntityType],
        limit: u16,
    ) -> impl Future<Output = Result<Vec<Entity<'static>>, Self::Err>> + Send;
}

/// The possible outputs of soup — one paginated page per query mode.
/// The page is a paginated cursor where
/// 1. The item type is the requested raw or enriched Soup representation
/// 1. The id type is [String] (this should be changed to uuid)
/// 1. The sort method matches the variant's query mode
/// 1. The filter type is an [Option] [EntityFilterAst]
#[derive(Debug)]
pub enum SoupOutput<T, Item = SoupItem<()>> {
    /// Page of a timestamp-sorted query.
    Simple(PaginatedCursor<Item, String, SimpleSortMethod, T>),
    /// Page of a frecency-sorted query.
    Frecency(PaginatedCursor<Item, String, Frecency, T>),
    /// Page of a touched-by-me query.
    Touched(PaginatedCursor<Item, String, TouchedByMe, T>),
    /// Page of a notified-at query.
    Notified(PaginatedCursor<Item, String, NotifiedAt, T>),
    /// Page sorted by a selected property's numeric key.
    Property(PaginatedCursor<Item, String, super::models::DynamicSort, T>),
}

impl<T, Item> SoupOutput<T, Item> {
    /// Maps the item type of the page, preserving the cursor.
    pub fn map<F, V>(self, f: F) -> SoupOutput<T, V>
    where
        F: FnMut(Item) -> V,
    {
        match self {
            SoupOutput::Simple(page) => SoupOutput::Simple(page.map(f)),
            SoupOutput::Property(page) => SoupOutput::Property(page.map(f)),
            SoupOutput::Frecency(page) => SoupOutput::Frecency(page.map(f)),
            SoupOutput::Touched(page) => SoupOutput::Touched(page.map(f)),
            SoupOutput::Notified(page) => SoupOutput::Notified(page.map(f)),
        }
    }

    /// Discards the cursor and returns the page's items.
    pub fn into_items(self) -> Vec<Item> {
        match self {
            SoupOutput::Simple(page) => page.items,
            SoupOutput::Property(page) => page.items,
            SoupOutput::Frecency(page) => page.items,
            SoupOutput::Touched(page) => page.items,
            SoupOutput::Notified(page) => page.items,
        }
    }

    /// Returns the page when this is a [`SoupOutput::Simple`] output.
    pub fn into_simple(self) -> Option<PaginatedCursor<Item, String, SimpleSortMethod, T>> {
        match self {
            SoupOutput::Simple(page) => Some(page),
            SoupOutput::Frecency(_)
            | SoupOutput::Touched(_)
            | SoupOutput::Notified(_)
            | SoupOutput::Property(_) => None,
        }
    }

    /// Returns the page when this is a [`SoupOutput::Frecency`] output.
    pub fn into_frecency(self) -> Option<PaginatedCursor<Item, String, Frecency, T>> {
        match self {
            SoupOutput::Frecency(page) => Some(page),
            SoupOutput::Property(_)
            | SoupOutput::Simple(_)
            | SoupOutput::Touched(_)
            | SoupOutput::Notified(_) => None,
        }
    }

    /// Returns the page when this is a [`SoupOutput::Touched`] output.
    pub fn into_touched(self) -> Option<PaginatedCursor<Item, String, TouchedByMe, T>> {
        match self {
            SoupOutput::Touched(page) => Some(page),
            SoupOutput::Property(_)
            | SoupOutput::Simple(_)
            | SoupOutput::Frecency(_)
            | SoupOutput::Notified(_) => None,
        }
    }

    /// Returns the page when this is a [`SoupOutput::Notified`] output.
    pub fn into_notified(self) -> Option<PaginatedCursor<Item, String, NotifiedAt, T>> {
        match self {
            SoupOutput::Notified(page) => Some(page),
            SoupOutput::Property(_)
            | SoupOutput::Simple(_)
            | SoupOutput::Frecency(_)
            | SoupOutput::Touched(_) => None,
        }
    }
}

impl<T, Item> TypeEraseCursor<Item> for SoupOutput<T, Item> {
    fn type_erase(self) -> PaginatedOpaqueCursor<Item> {
        match self {
            SoupOutput::Simple(page) => page.type_erase(),
            SoupOutput::Property(page) => page.type_erase(),
            SoupOutput::Frecency(page) => page.type_erase(),
            SoupOutput::Touched(page) => page.type_erase(),
            SoupOutput::Notified(page) => page.type_erase(),
        }
    }
}

#[cfg(test)]
mod test;

/// Service abstraction for executing user-facing soup queries.
pub trait SoupService: Send + Sync + 'static {
    /// Run a soup query without loading entity properties or frecency.
    ///
    /// `team_receipt` proves the user belongs to a team and may be used by
    /// filters that broaden visibility beyond the user's own mailboxes (e.g.
    /// `EmailFilters::crm_domains` / `crm_addresses`). Pass `None` when
    /// no CRM-scoped filter is active.
    fn get_user_soup<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<SoupOutput<T>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send;

    /// Run a Soup query and retain authoritative document server facts for
    /// expanded items.
    ///
    /// Implementations that do not opt into relation hydration leave every
    /// item's server facts empty. The production service overrides this method.
    fn get_user_soup_with_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<SoupOutput<T, SoupProjectionHydration>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        async move {
            self.get_user_soup(req, team_receipt).await.map(|output| {
                output.map(|item| SoupProjectionHydration {
                    item,
                    document_server_facts: None,
                    sort_key: None,
                })
            })
        }
    }

    /// One read of a cache sync lane: [`Self::get_user_soup`] for
    /// [`SoupLaneRead::Ids`], else [`Self::get_user_soup_with_projection`].
    /// Unlike a page, one read may return up to
    /// [`MAX_CONTACT_SYNC_CHUNK`](crm_core::contact_listing::MAX_CONTACT_SYNC_CHUNK)
    /// CRM contacts.
    fn get_user_soup_lane_read<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
        read: SoupLaneRead,
    ) -> impl Future<Output = Result<SoupOutput<T, SoupProjectionHydration>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        async move {
            match read {
                SoupLaneRead::Ids => self.get_user_soup(req, team_receipt).await.map(|output| {
                    output.map(|item| SoupProjectionHydration {
                        item,
                        document_server_facts: None,
                        sort_key: None,
                    })
                }),
                SoupLaneRead::Metadata | SoupLaneRead::Items => {
                    self.get_user_soup_with_projection(req, team_receipt).await
                }
            }
        }
    }

    /// Run a Soup query with authoritative document server facts and the
    /// touched and notified stamps of a `touched_by_me` or `notified_at` page,
    /// without frecency.
    ///
    /// Implementations without stamps return every item unstamped. The
    /// production service overrides this method, and a wrapper must forward
    /// it, or pages lose their stamps.
    fn get_user_soup_with_stamps_and_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<
        Output = Result<SoupOutput<T, SoupProjectionHydration<EnrichedSoupItem>>, SoupErr>,
    > + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        async move {
            self.get_user_soup_with_projection(req, team_receipt)
                .await
                .map(|output| {
                    output.map(|hydration| {
                        hydration.map(|item| {
                            EnrichedSoupItem::from(
                                item.map_extra(|()| SoupPropertiesField::default()),
                            )
                        })
                    })
                })
        }
    }

    /// Run a soup query and attach entity properties to the returned page.
    fn get_user_soup_with_properties<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send;

    /// Run a soup query and attach frecency to the returned page.
    fn get_user_soup_with_frecency<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send;

    /// Run a Soup query with frecency and authoritative document server facts
    /// for expanded items.
    fn get_user_soup_with_frecency_and_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<
        Output = Result<SoupOutput<T, SoupProjectionHydration<EnrichedSoupItem>>, SoupErr>,
    > + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        async move {
            self.get_user_soup_with_frecency(req, team_receipt)
                .await
                .map(|output| {
                    output.map(|item| SoupProjectionHydration {
                        item,
                        document_server_facts: None,
                        sort_key: None,
                    })
                })
        }
    }

    /// Run a soup query and attach both properties and frecency to the page.
    fn get_user_soup_with_properties_and_frecency<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>> + Send
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send;

    /// Run a grouped soup query for the authenticated user with properties.
    fn get_user_soup_grouped(
        &self,
        req: GroupedSortRequest<'_>,
    ) -> impl Future<
        Output = Result<
            impl Iterator<Item = ItemGroupingInfo<SoupPropertiesField>> + Send,
            SoupErr,
        >,
    > + Send;

    /// Run a grouped soup query without entity properties, for callers that
    /// resolve properties themselves.
    ///
    /// The default loads them through [`Self::get_user_soup_grouped`] and
    /// drops them; the production service overrides it to skip the read.
    fn get_user_soup_grouped_without_properties(
        &self,
        req: GroupedSortRequest<'_>,
    ) -> impl Future<Output = Result<impl Iterator<Item = ItemGroupingInfo> + Send, SoupErr>> + Send
    {
        async move {
            Ok(self
                .get_user_soup_grouped(req)
                .await?
                .map(|item| item.map_extra(|_| ())))
        }
    }

    /// Display text for group keys that `group_by` leaves unlabeled, such as
    /// the names behind entity-id keys, limited to what the user can read.
    /// Keys the grouping labels on its own, or the user cannot read, are left
    /// out.
    fn group_labels<'a>(
        &'a self,
        user_id: MacroUserIdStr<'a>,
        group_by: &'a GroupByField,
        keys: &'a [String],
    ) -> impl Future<Output = Result<GroupLabels, SoupErr>> + Send;

    /// Fetch the tag definitions visible to a user — their own plus their
    /// teams' — with options attached.
    fn caller_tag_sets<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinitionWithOptions>, SoupErr>> + Send;

    /// Fetch one hydrated page of one of the viewer's attention feeds (Home's
    /// work feed, the notifications inbox): entities with live attention or
    /// own work, newest `sort_at` first, each with its reason timestamps and
    /// authoritative server facts.
    ///
    /// Services without attention feeds reject the request. The production
    /// service overrides this method.
    fn get_attention_page(
        &self,
        req: AttentionSoupRequest,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> impl Future<Output = Result<AttentionSoupPage, SoupErr>> + Send {
        let _ = (req, team_receipt);
        async move {
            Err(SoupErr::SoupDbErr(anyhow::anyhow!(
                "this soup service does not serve attention feeds"
            )))
        }
    }

    /// The entities that may hold an unread row of one of the viewer's
    /// attention feeds: up to `limit` of each of `types` with an unseen
    /// notification, and the email threads with unread mail among the
    /// viewer's `limit` newest pending mail notifications. Nothing is gated
    /// or filtered; [`Self::get_attention_page`] restricted to these
    /// entities is.
    ///
    /// Services without attention feeds reject the request. The production
    /// service overrides this method.
    fn get_attention_unread_entities(
        &self,
        user: MacroUserIdStr<'static>,
        types: Vec<EntityType>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<Entity<'static>>, SoupErr>> + Send {
        let _ = (user, types, limit);
        async move {
            Err(SoupErr::SoupDbErr(anyhow::anyhow!(
                "this soup service does not serve attention feeds"
            )))
        }
    }
}

impl<S> SoupService for Arc<S>
where
    S: SoupService,
{
    async fn get_user_soup<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self).get_user_soup(req, team_receipt).await
    }

    async fn get_user_soup_with_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, SoupProjectionHydration>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_projection(req, team_receipt)
            .await
    }

    async fn get_user_soup_lane_read<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
        read: SoupLaneRead,
    ) -> Result<SoupOutput<T, SoupProjectionHydration>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_lane_read(req, team_receipt, read)
            .await
    }

    async fn get_user_soup_with_properties<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_properties(req, team_receipt)
            .await
    }

    async fn get_user_soup_with_frecency<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_frecency(req, team_receipt)
            .await
    }

    async fn get_user_soup_with_frecency_and_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, SoupProjectionHydration<EnrichedSoupItem>>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_frecency_and_projection(req, team_receipt)
            .await
    }

    async fn get_user_soup_with_stamps_and_projection<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, SoupProjectionHydration<EnrichedSoupItem>>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_stamps_and_projection(req, team_receipt)
            .await
    }

    async fn get_user_soup_with_properties_and_frecency<T>(
        &self,
        req: SoupRequest<T>,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        (**self)
            .get_user_soup_with_properties_and_frecency(req, team_receipt)
            .await
    }

    async fn get_user_soup_grouped(
        &self,
        req: GroupedSortRequest<'_>,
    ) -> Result<impl Iterator<Item = ItemGroupingInfo<SoupPropertiesField>> + Send, SoupErr> {
        (**self).get_user_soup_grouped(req).await
    }

    async fn get_user_soup_grouped_without_properties(
        &self,
        req: GroupedSortRequest<'_>,
    ) -> Result<impl Iterator<Item = ItemGroupingInfo> + Send, SoupErr> {
        (**self).get_user_soup_grouped_without_properties(req).await
    }

    async fn group_labels<'a>(
        &'a self,
        user_id: MacroUserIdStr<'a>,
        group_by: &'a GroupByField,
        keys: &'a [String],
    ) -> Result<GroupLabels, SoupErr> {
        (**self).group_labels(user_id, group_by, keys).await
    }

    async fn caller_tag_sets<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, SoupErr> {
        (**self).caller_tag_sets(user_id).await
    }

    async fn get_attention_page(
        &self,
        req: AttentionSoupRequest,
        team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<AttentionSoupPage, SoupErr> {
        (**self).get_attention_page(req, team_receipt).await
    }

    async fn get_attention_unread_entities(
        &self,
        user: MacroUserIdStr<'static>,
        types: Vec<EntityType>,
        limit: u16,
    ) -> Result<Vec<Entity<'static>>, SoupErr> {
        (**self)
            .get_attention_unread_entities(user, types, limit)
            .await
    }
}

/// No-op [`SoupService`] for binaries that need to satisfy the bound but
/// never serve soup queries — e.g. schema-only GraphQL SDL export. Every
/// method errors; swap for a real implementation if you actually need soup.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpSoupService;

fn no_op_soup_err() -> SoupErr {
    SoupErr::SoupDbErr(anyhow::anyhow!("no-op soup service"))
}

impl SoupService for NoOpSoupService {
    async fn get_user_soup<T>(
        &self,
        _req: SoupRequest<T>,
        _team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        Err(no_op_soup_err())
    }

    async fn get_user_soup_with_properties<T>(
        &self,
        _req: SoupRequest<T>,
        _team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        Err(no_op_soup_err())
    }

    async fn get_user_soup_with_frecency<T>(
        &self,
        _req: SoupRequest<T>,
        _team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        Err(no_op_soup_err())
    }

    async fn get_user_soup_with_properties_and_frecency<T>(
        &self,
        _req: SoupRequest<T>,
        _team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    ) -> Result<SoupOutput<T, EnrichedSoupItem>, SoupErr>
    where
        SoupRequest<T>: IntoSoupReqAst,
        T: Clone + Serialize + Send,
    {
        Err(no_op_soup_err())
    }

    async fn get_user_soup_grouped(
        &self,
        _req: GroupedSortRequest<'_>,
    ) -> Result<impl Iterator<Item = ItemGroupingInfo<SoupPropertiesField>> + Send, SoupErr> {
        Err::<std::vec::IntoIter<ItemGroupingInfo<SoupPropertiesField>>, _>(no_op_soup_err())
    }

    async fn group_labels<'a>(
        &'a self,
        _user_id: MacroUserIdStr<'a>,
        _group_by: &'a GroupByField,
        _keys: &'a [String],
    ) -> Result<GroupLabels, SoupErr> {
        Ok(GroupLabels::default())
    }

    async fn caller_tag_sets<'a>(
        &self,
        _user_id: MacroUserIdStr<'a>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, SoupErr> {
        Err(no_op_soup_err())
    }
}
