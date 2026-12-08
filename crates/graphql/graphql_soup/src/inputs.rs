use async_graphql::ID;
use chrono_tz::Tz;
use graphql_common::{GraphqlPropertyEntityType, parse_id};
use graphql_soup_filter_input::{
    GraphqlEmailView, GraphqlEntityFilterAst, GraphqlSimpleSortMethod,
};
use grouping_types::{GroupByField, GroupingConfig};
use item_filters::ast::{EntityFilterAst, properties::PropertyEntityType};
use macro_user_id::user_id::MacroUserIdStr;

/// Caller-defined property date-range inputs.
mod date_ranges;
use date_ranges::GraphqlPropertyBucketing;
use pagination_types::{
    Base64Str, CursorWithValAndFilter, NotifiedAt, SimpleSortMethod, TouchedByMe,
};
use uuid::Uuid;
use {
    soup_core::models::DynamicSort, soup_core::models::GroupedSortRequest,
    soup_core::models::SoupQuery, soup_core::models::SoupRequest,
    soup_core::models::SoupSortDirection, soup_core::models::SoupType,
};

/// Input for `Query.soup`.
#[derive(async_graphql::OneofObject)]
pub enum SoupInput {
    /// Start a new Soup query.
    Initial(Box<SoupInitialInput>),
    /// Continue a Soup query from an opaque cursor.
    Continuation(SoupContinuationInput),
}

/// Input for starting a Soup query.
#[derive(async_graphql::InputObject)]
pub struct SoupInitialInput {
    /// Maximum number of items to return. Defaults to 20, max 500.
    limit: Option<u16>,
    /// Whether to return expanded Soup items. Defaults to true.
    expand: Option<bool>,
    /// Timestamp or selected numeric property sort. Defaults to VIEWED_AT.
    /// Frecency is not supported by this GraphQL adapter.
    /// Flat PROPERTY reads omit calendar events, email, channels, calls, companies, and agent sessions;
    /// NAME reads channels only when they are the only items a request can return.
    sort_method: Option<GraphqlSimpleSortMethod>,
    /// Property definition selected for numeric property sorting.
    sort_property_definition_id: Option<ID>,
    /// Email preview view used when hydrating email Soup items.
    email_view: Option<GraphqlEmailView>,
    /// AST-shaped filters applied to each Soup entity type.
    filters: Option<GraphqlEntityFilterAst>,
    /// Direction to order the page in. Defaults to DESC.
    sort_direction: Option<GraphqlSortDirection>,
    /// Where the page reads its channels. Defaults to REPLICA.
    channel_reads: Option<SoupChannelReads>,
    /// IANA time zone the viewer reads dates in, such as
    /// `America/Los_Angeles`. A DATE property value without a time, stored
    /// at 00:00 UTC, is that calendar day: filters, a PROPERTY sort and
    /// date-range bins compare it as the day's midnight in this zone.
    /// Without it, every value compares by its instant.
    time_zone: Option<String>,
}

/// Input for continuing a Soup query.
#[derive(async_graphql::InputObject)]
pub struct SoupContinuationInput {
    /// Opaque cursor returned by a previous GraphQL Soup response.
    cursor: String,
    /// Whether to return expanded Soup items. Defaults to true.
    expand: Option<bool>,
    /// Email preview view used when hydrating email Soup items.
    email_view: Option<GraphqlEmailView>,
    /// Direction to order the page in. Defaults to DESC.
    ///
    /// The cursor does not carry it, so re-send whatever the initial query
    /// used or the continuation flips order mid-list.
    sort_direction: Option<GraphqlSortDirection>,
    /// Where the page reads its channels. Defaults to REPLICA. The cursor
    /// does not carry it, so re-send whatever the initial query used.
    channel_reads: Option<SoupChannelReads>,
    /// IANA time zone the viewer reads dates in, such as
    /// `America/Los_Angeles`. A DATE property value without a time, stored
    /// at 00:00 UTC, is that calendar day: filters, a PROPERTY sort and
    /// date-range bins compare it as the day's midnight in this zone.
    /// Without it, every value compares by its instant. The cursor does not
    /// carry it, so re-send whatever the initial query used.
    time_zone: Option<String>,
}

/// Where a Soup page reads its channels.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq, Default, Debug)]
pub enum SoupChannelReads {
    /// The default: the channel query reads the read replica, as ordinary
    /// Soup lists do.
    #[default]
    Replica,
    /// The channel query reads the primary, where the REST channel list reads
    /// it, so the page's channels, with their members and activity, reflect
    /// every membership change committed before it ran. Nothing else moves:
    /// other entity types and per-item lookups keep the database they read.
    /// Served only for channel directory pages: a timestamp sort (not NAME,
    /// PROPERTY or NOTIFIED_AT), newest first, at most 100 items, channel
    /// threads excluded by a nil-id filter, no `favoritesOnly: true`, no CRM
    /// association of any kind (company, contact or activity), neither as
    /// `crmAssociation` nor as a `crmAssociated` literal anywhere in the
    /// document filter (a CRM email scope is allowed), and either no
    /// channel filter or one that admits only
    /// channels it names by id: at most 100 id literals, with nothing beside
    /// them but at most two isParticipant literals in the whole tree. Any
    /// other page is refused.
    Primary,
}

/// Direction a Soup page is ordered in.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
pub enum GraphqlSortDirection {
    /// Oldest, or soonest-firing, first.
    Asc,
    /// Newest first.
    Desc,
}

impl GraphqlSortDirection {
    /// Convert this value into the domain representation.
    fn into_model(self) -> SoupSortDirection {
        match self {
            GraphqlSortDirection::Asc => SoupSortDirection::Asc,
            GraphqlSortDirection::Desc => SoupSortDirection::Desc,
        }
    }
}

/// Input for `Query.groupSoup`.
#[derive(async_graphql::OneofObject)]
pub enum GroupedSoupInput {
    /// Start a new grouped Soup query.
    Initial(Box<GroupedSoupInitialInput>),
    /// Continue one bin from a cursor returned by a previous grouped query.
    Continuation(GroupedSoupContinuationInput),
}

/// Input for starting a grouped Soup query.
#[derive(async_graphql::InputObject)]
pub struct GroupedSoupInitialInput {
    /// The field used to divide Soup items into bins.
    group_by: GraphqlGroupByInput,
    /// Maximum number of items to return per bin. Defaults to 20, max 500.
    limit: Option<u16>,
    /// Sort order within each bin. Defaults to `VIEWED_UPDATED`.
    /// Grouped PROPERTY reads retain calendar events; flat PROPERTY reads do not.
    sort_method: Option<GraphqlSimpleSortMethod>,
    /// Property definition selected for numeric property sorting.
    sort_property_definition_id: Option<ID>,
    /// Direction of property values. Defaults to DESC.
    sort_direction: Option<GraphqlSortDirection>,
    /// AST-shaped filters applied to each Soup entity type.
    filters: Option<GraphqlEntityFilterAst>,
    /// IANA time zone the viewer reads dates in, such as
    /// `America/Los_Angeles`. A DATE property value without a time, stored
    /// at 00:00 UTC, is that calendar day: filters, a PROPERTY sort and
    /// date-range bins compare it as the day's midnight in this zone.
    /// Without it, every value compares by its instant.
    time_zone: Option<String>,
}

/// Input for continuing a single grouped Soup bin.
#[derive(async_graphql::InputObject)]
pub struct GroupedSoupContinuationInput {
    /// The field used to divide Soup items into bins.
    group_by: GraphqlGroupByInput,
    /// The grouping key of the bin to continue.
    group_key: String,
    /// Opaque cursor returned for the bin by a previous grouped query.
    cursor: String,
    /// IANA time zone the viewer reads dates in, such as
    /// `America/Los_Angeles`. A DATE property value without a time, stored
    /// at 00:00 UTC, is that calendar day: filters, a PROPERTY sort and
    /// date-range bins compare it as the day's midnight in this zone.
    /// Without it, every value compares by its instant. The cursor does not
    /// carry it, so re-send whatever the initial query used.
    time_zone: Option<String>,
}

impl GroupedSoupInput {
    /// Convert this value into the grouped Soup domain request.
    pub(crate) fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
    ) -> async_graphql::Result<GroupedSortRequest<'static>> {
        match self {
            Self::Initial(input) => input.into_request(macro_user_id),
            Self::Continuation(input) => input.into_request(macro_user_id),
        }
    }
}

impl GroupedSoupInitialInput {
    /// Convert an initial input into the grouped Soup domain request.
    fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
    ) -> async_graphql::Result<GroupedSortRequest<'static>> {
        let filters = self
            .filters
            .map(GraphqlEntityFilterAst::into_ast)
            .transpose()?
            .unwrap_or_default();
        let sort_method = selected_sort(
            self.sort_method
                .unwrap_or(GraphqlSimpleSortMethod::ViewedUpdated),
            self.sort_property_definition_id,
            self.sort_direction,
        )?;
        let limit = self.limit.unwrap_or(20).clamp(1, 500);
        let zone = whole_days_in(self.time_zone)?;
        Ok(GroupedSortRequest::initial(
            macro_user_id,
            limit,
            sort_method,
            filters,
            GroupingConfig {
                field: self.group_by.into_group_by_field()?,
                group_key: None,
                per_group_limit: Some(u32::from(limit)),
            },
        )
        .read_whole_days_in(zone))
    }
}

impl GroupedSoupContinuationInput {
    /// Decode a bin cursor into the grouped Soup domain request.
    fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
    ) -> async_graphql::Result<GroupedSortRequest<'static>> {
        let zone = whole_days_in(self.time_zone)?;
        Ok(GroupedSortRequest::continue_from(
            macro_user_id,
            self.cursor,
            GroupingConfig {
                field: self.group_by.into_group_by_field()?,
                group_key: Some(self.group_key),
                per_group_limit: None,
            },
            None,
        )?
        .read_whole_days_in(zone))
    }
}

/// GraphQL representation of a field used to group Soup items.
#[derive(async_graphql::InputObject)]
struct GraphqlGroupByInput {
    /// The kind of grouping to perform.
    field: GraphqlGroupByField,
    /// Property definition to group by when `field` is `PROPERTY`.
    property_definition_id: Option<ID>,
    /// Optional property entity type restriction.
    entity_type: Option<GraphqlPropertyEntityType>,
    /// Optional caller-defined date ranges; requires PROPERTY grouping.
    bucketing: Option<GraphqlPropertyBucketing>,
}

impl GraphqlGroupByInput {
    /// Convert this input into the grouping domain model.
    fn into_group_by_field(self) -> async_graphql::Result<GroupByField> {
        match self.field {
            GraphqlGroupByField::Date => self.without_property_options(GroupByField::Date),
            GraphqlGroupByField::EntityType => {
                self.without_property_options(GroupByField::EntityType)
            }
            GraphqlGroupByField::Project => self.without_property_options(GroupByField::Project),
            GraphqlGroupByField::Property => {
                let property_definition_id = self.property_definition_id.ok_or_else(|| {
                    async_graphql::Error::new(
                        "propertyDefinitionId is required when grouping by PROPERTY",
                    )
                })?;
                let property_definition_id =
                    parse_id(property_definition_id, "propertyDefinitionId")?;
                let entity_type = self
                    .entity_type
                    .map(PropertyEntityType::try_from)
                    .transpose()
                    .map_err(|_| {
                        async_graphql::Error::new(
                            "CALL_RECORD is not supported for property grouping",
                        )
                    })?
                    .map(|entity_type| entity_type.to_string());

                Ok(GroupByField::Property {
                    property_definition_id,
                    entity_type,
                    bucketing: self.bucketing.map(TryInto::try_into).transpose()?,
                })
            }
        }
    }

    /// Reject property-only options for non-property grouping modes.
    fn without_property_options(
        self,
        group_by: GroupByField,
    ) -> async_graphql::Result<GroupByField> {
        if self.property_definition_id.is_some()
            || self.entity_type.is_some()
            || self.bucketing.is_some()
        {
            return Err(async_graphql::Error::new(
                "propertyDefinitionId, entityType and bucketing require PROPERTY grouping",
            ));
        }
        Ok(group_by)
    }
}

/// Grouping modes supported by grouped Soup.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
enum GraphqlGroupByField {
    /// Group into date buckets.
    Date,
    /// Group by Soup entity type.
    EntityType,
    /// Group by the Project property (initiative membership).
    Project,
    /// Group by a property value.
    Property,
}

impl SoupInput {
    /// Where this page reads its channels.
    pub(crate) fn channel_reads(&self) -> SoupChannelReads {
        match self {
            Self::Initial(input) => input.channel_reads,
            Self::Continuation(input) => input.channel_reads,
        }
        .unwrap_or_default()
    }

    /// Convert this value into the request representation.
    pub(crate) fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
        link_ids: Vec<Uuid>,
    ) -> async_graphql::Result<SoupRequest<EntityFilterAst>> {
        match self {
            Self::Initial(input) => input.into_request(macro_user_id, link_ids),
            Self::Continuation(input) => input.into_request(macro_user_id, link_ids),
        }
    }

    /// The cursor this input continues from, if it is a continuation.
    pub(crate) fn continuation_cursor(&self) -> Option<&str> {
        match self {
            Self::Initial(_) => None,
            Self::Continuation(input) => Some(&input.cursor),
        }
    }
}

impl SoupInitialInput {
    /// Convert an initial input into the request representation.
    fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
        link_ids: Vec<Uuid>,
    ) -> async_graphql::Result<SoupRequest<EntityFilterAst>> {
        let filter = self
            .filters
            .map(GraphqlEntityFilterAst::into_ast)
            .transpose()?
            .unwrap_or_default();
        let method = self
            .sort_method
            .unwrap_or(GraphqlSimpleSortMethod::ViewedAt);
        let cursor = if matches!(
            method,
            GraphqlSimpleSortMethod::Property | GraphqlSimpleSortMethod::Name
        ) {
            SoupQuery::Property(pagination_types::Query::Sort(
                selected_sort(
                    method,
                    self.sort_property_definition_id,
                    self.sort_direction,
                )?,
                filter,
            ))
        } else {
            if self.sort_property_definition_id.is_some() {
                return Err(async_graphql::Error::new(
                    "sortPropertyDefinitionId requires PROPERTY",
                ));
            }
            sort_query(method, filter)?
        }
        .read_whole_days_in(whole_days_in(self.time_zone)?);

        Ok(SoupRequest {
            soup_type: soup_type(self.expand),
            limit: self.limit.unwrap_or(20).min(500),
            sort_direction: sort_direction(&cursor, self.sort_direction)?,
            cursor,
            user: macro_user_id,
            email_preview_view: email_preview_view(self.email_view)?,
            link_ids,
        })
    }
}

impl SoupContinuationInput {
    /// Decode a cursor continuation into the request representation.
    fn into_request(
        self,
        macro_user_id: MacroUserIdStr<'static>,
        link_ids: Vec<Uuid>,
    ) -> async_graphql::Result<SoupRequest<EntityFilterAst>> {
        let cursor = Base64Str::<SoupContinuationCursor>::new_from_string(self.cursor)
            .decode_json()
            .map_err(|err| async_graphql::Error::new(format!("invalid cursor: {err}")))?;
        let (limit, cursor) = match cursor {
            SoupContinuationCursor::Property(cursor) => (
                cursor.limit,
                SoupQuery::Property(pagination_types::Query::Cursor(cursor)),
            ),
            SoupContinuationCursor::Simple(cursor) => {
                (cursor.limit, SoupQuery::new_cursor_simple(cursor))
            }
            SoupContinuationCursor::Notified(cursor) => {
                (cursor.limit, SoupQuery::new_cursor_notified(cursor))
            }
            SoupContinuationCursor::Touched(cursor) => {
                (cursor.limit, SoupQuery::new_cursor_touched(cursor))
            }
        };
        let limit = u16::try_from(limit).unwrap_or(500).min(500);
        let cursor = cursor.read_whole_days_in(whole_days_in(self.time_zone)?);

        Ok(SoupRequest {
            soup_type: soup_type(self.expand),
            limit,
            sort_direction: sort_direction(&cursor, self.sort_direction)?,
            cursor,
            user: macro_user_id,
            email_preview_view: email_preview_view(self.email_view)?,
            link_ids,
        })
    }
}

/// The viewer's zone, named as the tz database names it.
fn whole_days_in(time_zone: Option<String>) -> async_graphql::Result<Option<Tz>> {
    time_zone
        .map(|name| {
            name.parse::<Tz>()
                .map_err(|_| async_graphql::Error::new("timeZone is not an IANA time zone"))
        })
        .transpose()
}

/// Decode an opaque timestamp-sort Soup cursor.
pub(crate) fn decode_simple_cursor(
    cursor: String,
) -> async_graphql::Result<CursorWithValAndFilter<Uuid, SimpleSortMethod, EntityFilterAst>> {
    Base64Str::<CursorWithValAndFilter<Uuid, SimpleSortMethod, EntityFilterAst>>::new_from_string(
        cursor,
    )
    .decode_json()
    .map_err(|err| async_graphql::Error::new(format!("invalid cursor: {err}")))
}

/// Decode ordinary timestamp, notification, touched, and property position cursors.
/// Simple must stay before Property: a timestamp property position would also
/// decode as a simple cursor. Notified (`"notified_at"`) and touched (`null`)
/// sort markers decode only as their own kind.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum SoupContinuationCursor {
    /// An existing timestamp-sorted continuation.
    Simple(CursorWithValAndFilter<Uuid, SimpleSortMethod, EntityFilterAst>),
    /// A notification continuation, including channel-thread string identifiers.
    Notified(CursorWithValAndFilter<String, NotifiedAt, EntityFilterAst>),
    /// A touched-by-me continuation; entity ids stay raw strings, as the keyset
    /// compares them byte-for-byte.
    Touched(CursorWithValAndFilter<String, TouchedByMe, EntityFilterAst>),
    /// Selected-property position through the ordinary query.
    Property(CursorWithValAndFilter<Uuid, DynamicSort, EntityFilterAst>),
}

/// Convert the optional GraphQL sort direction into the domain representation.
/// Notified and touched pages are keyset-ordered newest first, so ascending is
/// rejected rather than silently ignored.
fn sort_direction(
    cursor: &SoupQuery<EntityFilterAst>,
    direction: Option<GraphqlSortDirection>,
) -> async_graphql::Result<SoupSortDirection> {
    let direction = direction
        .map(GraphqlSortDirection::into_model)
        .unwrap_or_default();
    if direction == SoupSortDirection::Asc {
        match cursor {
            SoupQuery::Notified(_) => {
                return Err(async_graphql::Error::new(
                    "sortDirection ASC is not supported with NOTIFIED_AT",
                ));
            }
            SoupQuery::Touched(_) => {
                return Err(async_graphql::Error::new(
                    "sortDirection ASC is not supported with TOUCHED_BY_ME",
                ));
            }
            SoupQuery::Simple(_) | SoupQuery::Frecency(_) | SoupQuery::Property(_) => {}
        }
    }
    Ok(direction)
}

/// Convert the optional GraphQL expansion flag into the domain representation.
fn soup_type(expand: Option<bool>) -> SoupType {
    match expand {
        Some(false) => SoupType::UnExpanded,
        Some(true) | None => SoupType::Expanded,
    }
}

/// The email preview view name of `view`.
fn preview_view_str(view: GraphqlEmailView) -> &'static str {
    match view {
        GraphqlEmailView::Inbox => "inbox",
        GraphqlEmailView::Drafts => "drafts",
        GraphqlEmailView::Sent => "sent",
        GraphqlEmailView::All => "all",
        GraphqlEmailView::Starred => "starred",
        GraphqlEmailView::Important => "important",
        GraphqlEmailView::Other => "other",
        GraphqlEmailView::Spam => "spam",
        GraphqlEmailView::Trash => "trash",
    }
}

/// Convert the optional GraphQL email view into the domain representation.
fn email_preview_view(
    email_view: Option<GraphqlEmailView>,
) -> async_graphql::Result<email_core::models::PreviewView> {
    email_view
        .map(preview_view_str)
        .unwrap_or("inbox")
        .parse()
        .map_err(async_graphql::Error::new)
}

// Filter input types and their authoritative materialization live in
// `graphql_soup_filter_input`, shared with the browser cache composition root.

/// Convert into a grouped sort, rejecting the flat-only notification mode.
pub(crate) fn simple_sort_model(
    method: GraphqlSimpleSortMethod,
) -> async_graphql::Result<SimpleSortMethod> {
    Ok(match method {
        GraphqlSimpleSortMethod::ViewedAt => SimpleSortMethod::ViewedAt,
        GraphqlSimpleSortMethod::CreatedAt => SimpleSortMethod::CreatedAt,
        GraphqlSimpleSortMethod::UpdatedAt => SimpleSortMethod::UpdatedAt,
        GraphqlSimpleSortMethod::ViewedUpdated => SimpleSortMethod::ViewedUpdated,
        GraphqlSimpleSortMethod::Property => {
            return Err(async_graphql::Error::new(
                "property sort requires sortPropertyDefinitionId",
            ));
        }
        GraphqlSimpleSortMethod::Name => {
            return Err(async_graphql::Error::new("NAME is not a timestamp sort"));
        }
        GraphqlSimpleSortMethod::NotifiedAt => {
            return Err(async_graphql::Error::new(
                "NOTIFIED_AT is only supported by soup",
            ));
        }
        GraphqlSimpleSortMethod::TouchedByMe => {
            return Err(async_graphql::Error::new(
                "TOUCHED_BY_ME is only supported by soup",
            ));
        }
    })
}

/// Build an ordinary timestamp, notification, or touched query.
fn sort_query<T>(
    method: GraphqlSimpleSortMethod,
    filters: T,
) -> async_graphql::Result<SoupQuery<T>> {
    match method {
        GraphqlSimpleSortMethod::NotifiedAt => return Ok(SoupQuery::new_sort_notified(filters)),
        GraphqlSimpleSortMethod::TouchedByMe => return Ok(SoupQuery::new_sort_touched(filters)),
        _ => {}
    }
    Ok(SoupQuery::new_sort_simple(
        simple_sort_model(method)?,
        filters,
    ))
}

#[cfg(test)]
mod tests;

/// Select a numeric property or preserve the ordinary timestamp sort.
fn selected_sort(
    method: GraphqlSimpleSortMethod,
    property: Option<ID>,
    direction: Option<GraphqlSortDirection>,
) -> async_graphql::Result<DynamicSort> {
    if method == GraphqlSimpleSortMethod::Name {
        if property.is_some() {
            return Err(async_graphql::Error::new(
                "sortPropertyDefinitionId requires PROPERTY",
            ));
        }
        return Ok(DynamicSort::name(
            direction
                .map(GraphqlSortDirection::into_model)
                .unwrap_or_default(),
        ));
    }
    if method == GraphqlSimpleSortMethod::Property {
        return Ok(DynamicSort::Property {
            property_definition_id: parse_id(
                property.ok_or_else(|| {
                    async_graphql::Error::new("PROPERTY requires sortPropertyDefinitionId")
                })?,
                "sortPropertyDefinitionId",
            )?,
            direction: direction
                .map(GraphqlSortDirection::into_model)
                .unwrap_or_default(),
            whole_days_in: None,
        });
    }
    if property.is_some() {
        return Err(async_graphql::Error::new(
            "sortPropertyDefinitionId requires PROPERTY",
        ));
    }
    simple_sort_model(method).map(Into::into)
}
