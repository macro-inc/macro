//! This module exposes a expanded dynamic query builder which is able to build specific soup queries
//! which filter out content basd on some input ast

#[cfg(test)]
mod test;

mod database;
mod database_row;
mod document_ids;
mod feed;
mod fenced_arm;
mod form;
mod initiative;
mod property_filter;
mod required_reference;

use database::{
    build_database_filter, database_candidates_named, database_opted_in, database_top_clause,
};
use database_row::{build_database_row_filter, database_row_opted_in, database_row_top_clause};
pub(in crate::pg_soup_repo) use document_ids::DocumentIdArrays;
use feed::{Feed, FeedArm, FeedReads, OrderedScans};
use fenced_arm::{FencedArm, Ids, Page};
use form::{build_form_filter, form_candidates_named, form_opted_in, form_top_clause};
use initiative::initiative_top_clause;
pub(in crate::pg_soup_repo) use initiative::{
    build_initiative_filter, initiative_access_clause, initiative_opted_in,
};

#[cfg(test)]
use item_filters::ast::initiative::InitiativeLiteral;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use document_sub_type::DocumentSubType;
use filter_ast::Expr;
use item_filters::ast::{
    EntityFilterAst,
    calendar_event::CalendarEventLiteral,
    chat::ChatLiteral,
    database::DatabaseLiteral,
    date::DateLiteral,
    document::DocumentLiteral,
    email::Email,
    form::FormLiteral,
    project::ProjectLiteral,
    properties::{
        PropertiesLiteral, PropertyEntityType, PropertyMatchValue,
        properties_filter_matches_propertyless,
    },
    share_source::ShareSource,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use pagination_types::{Query, SimpleSortMethod};
use recursion::CollapsibleExt;
use soup_types::{
    calendar_event::SoupCalendarEvent,
    chat::SoupChat,
    database::SoupDatabase,
    database_row::SoupDatabaseRow,
    document::{SoupDocument, SoupDocumentSubType},
    form::SoupForm,
    initiative::SoupInitiative,
    item::SoupItem,
    project::SoupProject,
};
use sqlx::{
    PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction, postgres::PgRow,
    prelude::FromRow,
};
use system_properties_core::model::SystemPropertyKey;
use tracing::Instrument;
use uuid::Uuid;

use crate::pg_soup_repo::candidate_gates::PER_CANDIDATE;
use crate::pg_soup_repo::grouping::{
    GroupJoinClause, group_join_clause, group_order_expr, group_select_expr, option_id_sql,
    property_date_expression, property_value_sql, zone_of,
};
use crate::pg_soup_repo::{parse_folder_id, type_err};
use grouping_types::{GroupByField, GroupingConfig, date_bucket_sql_order};
use required_reference::{ReferenceArm, ReferencedArm, ReferencedArms, RequiredPropertyReference};
use soup_core::models::{
    DynamicSort, SoupDocumentServerFacts, SoupProjectionHydration, SoupSortDirection,
    grouping::ItemGroupingInfo,
};

fn property_sort_join(sort: DynamicSort, parameter: usize) -> String {
    let DynamicSort::Property { whole_days_in, .. } = sort else {
        return String::new();
    };
    let property_definition_id = format!("${parameter}::uuid");
    let data_type =
        format!("(SELECT data_type FROM property_definitions WHERE id = {property_definition_id})");
    let value = property_value_sql(
        "ep_sort",
        &property_definition_id,
        &data_type,
        "NULL::jsonb",
        "po_group",
        whole_days_in,
    );
    format!(
        r#" LEFT JOIN entity_properties ep_sort
        ON ep_sort.property_definition_id = ${parameter}::uuid
            AND ep_sort.entity_id = all_items.id::text
            AND ep_sort.entity_type = all_items.property_entity_type
        LEFT JOIN LATERAL (SELECT ({key})::{sql_type} AS key) property_sort ON true "#,
        key = value.sort_key,
        sql_type = value.sort_type,
    )
}

fn sort_key_expression(enabled: bool) -> &'static str {
    if enabled {
        "property_sort.key"
    } else {
        "0::double precision"
    }
}

/// The key a name sort orders and pages on.
///
/// ICU's root collation, not the database default: the web re-sorts loaded
/// rows with `localeCompare(…, 'und')`, the same ICU root order, while the
/// default libc collation ignores punctuation and would page "10. Wrap"
/// before "1. Intro".
fn name_sort_key(name_sql: &str) -> String {
    format!(r#"lower({name_sql}) COLLATE "und-x-icu""#)
}

/// The `sort_name` column one union arm contributes to a name-sorted page.
///
/// Lower-cased and collated here so the page order, the keyset, and the
/// cursor comparison all read the same expression.
fn name_sort_column(enabled: bool, name_sql: &str) -> String {
    if enabled {
        format!(", {} as sort_name", name_sort_key(name_sql))
    } else {
        String::new()
    }
}

/// The caller's source-id array, after the existing query parameters and the
/// optional property (definition plus key) or name (key only) sort binds.
fn source_ids_slot(sort: DynamicSort, grouped: bool) -> usize {
    let fixed_parameters = if grouped { 10 } else { 8 };
    let sort_parameters = match sort {
        DynamicSort::Property { .. } => 2,
        DynamicSort::Name { .. } => 1,
        DynamicSort::Timestamp(_) => 0,
    };
    fixed_parameters + sort_parameters + 1
}

/// Parameter slots binding the viewer's partitioned share-provenance source arrays.
/// Bound only when a filter contains a [`ShareSource`] literal so unaffected queries
/// keep their exact existing SQL and parameter layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct ShareSourceSlots {
    pub(in crate::pg_soup_repo) direct: usize,
    pub(in crate::pg_soup_repo) team_or_channel: usize,
}

/// The bind slot of the source ids whose grant on an item rules it out, such
/// as the viewer's direct sources when a list holds only team and channel
/// shares. It renders as its SQL parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct ExcludedSources(usize);

impl std::fmt::Display for ExcludedSources {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "${}", self.0)
    }
}

/// Whether `expr` mentions any [`ShareSource`] literal.
fn expr_contains_share_source<T>(
    expr: &Expr<T>,
    is_share_source: impl Fn(&T) -> bool + Copy,
) -> bool {
    match expr {
        Expr::And(a, b) | Expr::Or(a, b) => {
            expr_contains_share_source(a, is_share_source)
                || expr_contains_share_source(b, is_share_source)
        }
        Expr::Not(a) => expr_contains_share_source(a, is_share_source),
        Expr::Literal(lit) => is_share_source(lit),
    }
}

/// Whether any arm of `filter_ast` references [`ShareSource`].
fn filter_uses_share_source(filter_ast: &EntityFilterAst) -> bool {
    filter_ast.document_filter.as_deref().is_some_and(|expr| {
        expr_contains_share_source(expr, |lit| matches!(lit, DocumentLiteral::ShareSource(_)))
    }) || filter_ast.project_filter.as_deref().is_some_and(|expr| {
        expr_contains_share_source(expr, |lit| matches!(lit, ProjectLiteral::ShareSource(_)))
    }) || filter_ast.database_filter.as_deref().is_some_and(|expr| {
        expr_contains_share_source(expr, |lit| matches!(lit, DatabaseLiteral::ShareSource(_)))
    }) || filter_ast.form_filter.as_deref().is_some_and(|expr| {
        expr_contains_share_source(expr, |lit| matches!(lit, FormLiteral::ShareSource(_)))
    })
}

/// Parameter slots for `(direct_source_ids, team_or_channel_source_ids)` when
/// `filter_ast` uses [`ShareSource`], or `None` otherwise.
fn share_source_slots(
    filter_ast: &EntityFilterAst,
    sort: DynamicSort,
    grouped: bool,
) -> Option<ShareSourceSlots> {
    if !filter_uses_share_source(filter_ast) {
        return None;
    }
    let base = source_ids_slot(sort, grouped);
    Some(ShareSourceSlots {
        direct: base + 1,
        team_or_channel: base + 2,
    })
}

/// First document-ID array slot for a query with optional share-source array binds.
fn first_document_id_slot_for(
    filter_ast: &EntityFilterAst,
    sort: DynamicSort,
    grouped: bool,
) -> usize {
    source_ids_slot(sort, grouped)
        + if filter_uses_share_source(filter_ast) {
            3
        } else {
            1
        }
}

/// First document-ID array, after the caller's source ids (for queries without
/// share-source binds).
#[cfg(test)]
fn first_document_id_slot(sort: DynamicSort, grouped: bool) -> usize {
    source_ids_slot(sort, grouped) + 1
}

/// Direction of a keyed (property or name) page, or `None` for timestamps.
fn keyed_direction(sort: DynamicSort) -> Option<SoupSortDirection> {
    match sort {
        DynamicSort::Property { direction, .. } | DynamicSort::Name { direction, .. } => {
            Some(direction)
        }
        DynamicSort::Timestamp(_) => None,
    }
}

/// The bind slot of the cursor's sort timestamp: null on a first page.
const CURSOR_TIMESTAMP: usize = 4;

/// The bind slot of the cursor's item id.
const CURSOR_ID: usize = 5;

/// Whether a row follows the cursor's row in a page's newest-first order.
fn follows_cursor(timestamp: &str, id: &str) -> String {
    format!("({timestamp}, {id}::text) < (${CURSOR_TIMESTAMP}, ${CURSOR_ID})")
}

/// A timestamp-sorted page's cursor predicate: every row on a first page, then
/// the rows that follow the cursor's.
fn timestamp_keyset(timestamp: &str, id: &str) -> String {
    let follows_cursor = follows_cursor(timestamp, id);
    format!("(${CURSOR_TIMESTAMP}::timestamptz IS NULL OR {follows_cursor})")
}

// The non-null and missing-key branches both follow SQL's NULLS LAST order.
fn keyed_keyset(
    direction: SoupSortDirection,
    key: &str,
    cursor_key: &str,
    timestamp: &str,
    id: &str,
) -> String {
    let comparison = match direction {
        SoupSortDirection::Asc => ">",
        SoupSortDirection::Desc => "<",
    };
    let follows_cursor = follows_cursor(timestamp, id);
    format!(
        "(${CURSOR_TIMESTAMP}::timestamptz IS NULL OR (
            ({cursor_key} IS NULL AND {key} IS NULL
                AND {follows_cursor})
            OR ({cursor_key} IS NOT NULL AND (
                {key} IS NULL OR {key} {comparison} {cursor_key}
                OR ({key} = {cursor_key}
                    AND {follows_cursor})
            ))))"
    )
}

fn property_keyset(
    sort: DynamicSort,
    key: &str,
    cursor_key: usize,
    timestamp: &str,
    id: &str,
) -> String {
    let direction = keyed_direction(sort).expect("timestamp uses the deployed tuple predicate");
    keyed_keyset(
        direction,
        key,
        &format!("${cursor_key}::double precision"),
        timestamp,
        id,
    )
}

/// The cursor's own name is stored with its original case; lower and collate
/// it to match the `sort_name` column.
fn name_keyset(
    sort: DynamicSort,
    key: &str,
    cursor_name: usize,
    timestamp: &str,
    id: &str,
) -> String {
    let direction = keyed_direction(sort).expect("timestamp uses the deployed tuple predicate");
    keyed_keyset(
        direction,
        key,
        &name_sort_key(&format!("${cursor_name}::text")),
        timestamp,
        id,
    )
}

fn page_order(sort: DynamicSort, key: &str, timestamp: &str, id: &str) -> String {
    match keyed_direction(sort) {
        Some(direction) => {
            let direction = match direction {
                SoupSortDirection::Asc => "ASC",
                SoupSortDirection::Desc => "DESC",
            };
            format!("{key} {direction} NULLS LAST, {timestamp} DESC, {id} DESC")
        }
        None => format!("{timestamp} DESC, {id} DESC"),
    }
}

fn date_range_group_expression(grouping: &GroupingConfig) -> Option<String> {
    let (_, ranges) = grouping.field.date_ranges()?;
    let date = property_date_expression("ep_group", ranges.whole_days_in);
    let mut sql = format!("CASE WHEN ep_group.data_type != 'DATE' OR ({date}) IS NULL THEN '-1'");
    for (index, range) in ranges.ranges.iter().enumerate() {
        let start = range
            .start
            .map(|bound| format!("({date}) >= '{}'::timestamptz", bound.to_rfc3339()));
        let end = range
            .end
            .map(|bound| format!("({date}) < '{}'::timestamptz", bound.to_rfc3339()));
        let bounds = start
            .into_iter()
            .chain(end)
            .collect::<Vec<_>>()
            .join(" AND ");
        sql.push_str(&format!(
            " WHEN {} THEN '{index}'",
            if bounds.is_empty() { "TRUE" } else { &bounds }
        ));
    }
    sql.push_str(" ELSE '-1' END");
    Some(sql)
}
static PREFIX: &str = r#"
    WITH user_source_ids AS (
        SELECT cp.channel_id::text as source_id FROM comms_channel_participants cp
            WHERE cp.user_id = $1 AND cp.left_at IS NULL
        UNION ALL
        SELECT t.team_id::text FROM team_user t
            WHERE t.user_id = $1
        UNION ALL
        SELECT $1
    ),
"#;

/// The caller's `entity_access` source ids, partitioned by share provenance:
/// `direct` holds the viewer id (direct shares and `@mentions`) plus active DM
/// channels; `team_or_channel` holds teams and active non-DM channels.
struct UserSources {
    all: Vec<String>,
    direct: Vec<String>,
    team_or_channel: Vec<String>,
}

/// Fetches the caller's `user_source_ids` partitioned by direct (self + DM) vs
/// team/channel provenance in one statement.
async fn fetch_user_sources(
    connection: &mut PgConnection,
    user_id: &str,
) -> Result<UserSources, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT cp.channel_id::text AS "source_id",
               COALESCE(c.channel_type = 'direct_message', FALSE) AS "is_direct"
        FROM comms_channel_participants cp
        LEFT JOIN comms_channels c ON c.id = cp.channel_id
        WHERE cp.user_id = $1 AND cp.left_at IS NULL
        UNION ALL
        SELECT t.team_id::text AS "source_id",
               FALSE AS "is_direct"
        FROM team_user t
        WHERE t.user_id = $1
        UNION ALL
        SELECT $1 AS "source_id",
               TRUE AS "is_direct"
        "#,
        user_id
    )
    .fetch_all(connection)
    .await?;

    let mut all = Vec::with_capacity(rows.len());
    let mut direct = Vec::new();
    let mut team_or_channel = Vec::new();
    for row in rows {
        let Some(source_id) = row.source_id else {
            continue;
        };
        if row.is_direct.unwrap_or(false) {
            direct.push(source_id.clone());
        } else {
            team_or_channel.push(source_id.clone());
        }
        all.push(source_id);
    }
    Ok(UserSources {
        all,
        direct,
        team_or_channel,
    })
}

#[cfg(test)]
async fn fetch_user_source_ids(
    connection: &mut PgConnection,
    user_id: &str,
) -> Result<Vec<String>, sqlx::Error> {
    fetch_user_sources(connection, user_id)
        .await
        .map(|sources| sources.all)
}

// -- Lightweight top clauses: only id + sort_ts (plus filter-required joins) --

static DOCUMENT_TASK_PROPERTY_JOINS: &str = r#"
                LEFT JOIN entity_properties ep_assignees
                    ON dt.sub_type = 'task'
                    AND ep_assignees.entity_id = d.id
                    AND ep_assignees.entity_type = 'TASK'
                    AND ep_assignees.property_definition_id = $8
                LEFT JOIN entity_properties ep_status
                    ON dt.sub_type = 'task'
                    AND ep_status.entity_id = d.id
                    AND ep_status.entity_type = 'TASK'
                    AND ep_status.property_definition_id = $7
"#;

fn document_top_clause(
    sort_method: SimpleSortMethod,
    needs_sub_type_join: bool,
    property_sort: bool,
    name_sort: bool,
    task_only: bool,
) -> String {
    let sub_type_join = if needs_sub_type_join || (property_sort && !task_only) {
        r#"                LEFT JOIN document_sub_type dt ON dt.document_id = d.id
"#
    } else {
        ""
    };
    let property_column = match (property_sort, task_only) {
        (true, true) => ", 'TASK'::property_entity_type as property_entity_type",
        (true, false) => {
            ", CASE WHEN dt.sub_type = 'task' THEN 'TASK'::property_entity_type ELSE 'DOCUMENT'::property_entity_type END as property_entity_type"
        }
        (false, _) => "",
    };
    let name_column = name_sort_column(name_sort, "d.name");
    format!(
        r#"
                SELECT
                    'document'::text as item_type,
                    d.id,
                    {}::timestamptz as sort_ts{property_column}{name_column}
                FROM "Document" d
{}"#,
        top_sort_expr("d", sort_method),
        sub_type_join
    )
}

fn chat_top_clause(sort_method: SimpleSortMethod, property_sort: bool, name_sort: bool) -> String {
    let user_history_join = if top_needs_user_history(sort_method) {
        r#"                LEFT JOIN "UserHistory" uh ON uh."itemId" = c.id AND uh."itemType" = 'chat' AND uh."userId" = $1
"#
    } else {
        ""
    };
    let property_column = if property_sort {
        ", 'CHAT'::property_entity_type as property_entity_type"
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "c.name");
    format!(
        r#"
                SELECT
                    'chat'::text as item_type,
                    c.id,
                    {}::timestamptz as sort_ts{property_column}{name_column}
                FROM "Chat" c
{}"#,
        top_sort_expr("c", sort_method),
        user_history_join
    )
}

fn project_top_clause(
    sort_method: SimpleSortMethod,
    property_sort: bool,
    name_sort: bool,
) -> String {
    let user_history_join = if top_needs_user_history(sort_method) {
        r#"                LEFT JOIN "UserHistory" uh
                    ON uh."itemId" = p.id
                    AND uh."itemType" = 'project'
                    AND uh."userId" = $1
"#
    } else {
        ""
    };
    let property_column = if property_sort {
        ", 'PROJECT'::property_entity_type as property_entity_type"
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "p.name");
    format!(
        r#"
                SELECT
                    'project'::text as item_type,
                    p.id,
                    {}::timestamptz as sort_ts{property_column}{name_column}
                FROM "Project" p
{}"#,
        top_sort_expr("p", sort_method),
        user_history_join
    )
}

// -- Grouped top clauses: include project_id for grouping support --

fn grouped_document_top_clause(
    sort_method: SimpleSortMethod,
    needs_sub_type_join: bool,
    name_sort: bool,
    task_only: bool,
) -> String {
    let sort_ts = top_sort_expr("d", sort_method);
    let property_entity_type = if task_only {
        "'TASK'::property_entity_type"
    } else {
        "CASE WHEN dt.sub_type = 'task' THEN 'TASK'::property_entity_type ELSE 'DOCUMENT'::property_entity_type END"
    };
    let sub_type_join = if needs_sub_type_join || !task_only {
        "LEFT JOIN document_sub_type dt ON dt.document_id = d.id"
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "d.name");
    format!(
        r#"
                SELECT
                    'document'::text as item_type,
                    d.id,
                    {sort_ts}::timestamptz as sort_ts,
                    d."projectId"::text as project_id,
                    {property_entity_type} as property_entity_type{name_column}
                FROM "Document" d
                {sub_type_join}
"#
    )
}

fn grouped_chat_top_clause(sort_method: SimpleSortMethod, name_sort: bool) -> String {
    let sort_ts = top_sort_expr("c", sort_method);
    let user_history_join = if top_needs_user_history(sort_method) {
        r#"LEFT JOIN "UserHistory" uh ON uh."itemId" = c.id AND uh."itemType" = 'chat' AND uh."userId" = $1"#
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "c.name");
    format!(
        r#"
                SELECT
                    'chat'::text as item_type,
                    c.id,
                    {sort_ts}::timestamptz as sort_ts,
                    c."projectId"::text as project_id,
                    'CHAT'::property_entity_type as property_entity_type{name_column}
                FROM "Chat" c
                {user_history_join}
"#
    )
}

fn grouped_project_top_clause(sort_method: SimpleSortMethod, name_sort: bool) -> String {
    let sort_ts = top_sort_expr("p", sort_method);
    let user_history_join = if top_needs_user_history(sort_method) {
        r#"LEFT JOIN "UserHistory" uh ON uh."itemId" = p.id AND uh."itemType" = 'project' AND uh."userId" = $1"#
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "p.name");
    format!(
        r#"
                SELECT
                    'project'::text as item_type,
                    p.id,
                    {sort_ts}::timestamptz as sort_ts,
                    p."parentId"::text as project_id,
                    'PROJECT'::property_entity_type as property_entity_type{name_column}
                FROM "Project" p
                {user_history_join}
"#
    )
}

fn grouped_calendar_event_top_clause(sort_method: SimpleSortMethod, name_sort: bool) -> String {
    let sort_ts = match sort_method {
        SimpleSortMethod::CreatedAt => "event.created_at",
        SimpleSortMethod::ViewedAt => "'1970-01-01 00:00:00+00'",
        SimpleSortMethod::UpdatedAt | SimpleSortMethod::ViewedUpdated => {
            "GREATEST(event.updated_at, event.last_reminder_fired_at)"
        }
    };
    let name_column = name_sort_column(name_sort, "event.title");
    format!(
        r#"
                SELECT
                    'calendar_event'::text as item_type,
                    event.id::text as id,
                    {sort_ts}::timestamptz as sort_ts,
                    NULL::text as project_id,
                    'CALENDAR_EVENT'::property_entity_type as property_entity_type{name_column}
                FROM calendar_events event
                WHERE (
                      event.owner_id = $1
                      OR EXISTS (
                          SELECT 1
                          FROM macro_user_links link
                          WHERE link.link_id = event.source_link_id
                            AND link.primary_macro_id = $1
                      )
                  )
"#
    )
}

// -- Detail clauses: full columns, joined back from TopItems --

static DOCUMENT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'document' as "item_type",
            d.id as "id",
            CAST(COALESCE(di.id, db.id) as TEXT) as "document_version_id",
            d.owner as "user_id",
            d.name as "name",
            d."branchedFromId" as "branched_from_id",
            d."branchedFromVersionId" as "branched_from_version_id",
            d."documentFamilyId" as "document_family_id",
            d."fileType" as "file_type",
            d.appearance as "appearance",
            d."createdAt"::timestamptz as "created_at",
            d."updatedAt"::timestamptz as "updated_at",
            d."projectId" as "project_id",
            NULL as "is_persistent",
            NULL::text as "model",
            di.sha as "sha",
            dt.sub_type as "sub_type",
            EXISTS (
                SELECT 1
                FROM document_email de
                WHERE de.document_id = d.id
            ) as "is_email_attachment",
            (
                dt.sub_type IS DISTINCT FROM 'task'
                OR EXISTS (
                    SELECT 1
                    FROM entity_properties ep_assignees_projection
                    WHERE ep_assignees_projection.entity_id = d.id
                        AND ep_assignees_projection.entity_type = 'TASK'
                        AND ep_assignees_projection.property_definition_id = $8
                        AND ep_assignees_projection.values->'value' @> jsonb_build_array(
                            jsonb_build_object('entity_id', $1)
                        )
                )
            ) as "is_important",
            ARRAY(
                SELECT status_option_id::uuid
                FROM jsonb_array_elements_text(
                    CASE
                        WHEN jsonb_typeof(ep_status.values->'value') = 'array'
                        THEN ep_status.values->'value'
                        ELSE '[]'::jsonb
                    END
                ) AS status_option_id
            ) || ARRAY_REMOVE(ARRAY[ep_status.status_source_option_id], NULL) || ARRAY(
                -- Until its catalog's repoint, a built-in reads as the catalog's copy:
                -- one probe of the per-owner source index (LIMIT 1 keeps it a probe).
                SELECT copy.id
                FROM task_catalog_bindings binding
                CROSS JOIN LATERAL (
                    SELECT own.id FROM property_options own
                    WHERE own.source_option_id = (ep_status.values->'value'->>0)::uuid
                        AND COALESCE(own.owner_user_id, '') = CASE WHEN binding.scope_kind = 'personal'
                            THEN COALESCE(binding.user_id, '') ELSE '' END
                        AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            = CASE WHEN binding.scope_kind = 'team'
                            THEN COALESCE(binding.team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            ELSE '00000000-0000-0000-0000-000000000000'::uuid END
                    LIMIT 1
                ) copy
                WHERE binding.document_id = d.id
                    AND ep_status.status_source_option_id IS NULL
            ) as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            t.sort_ts as "sort_ts",
            t.sort_key as "sort_key",
            CASE
                WHEN dt.sub_type = 'task'
                    AND ep_status.status_option_group = $6
                THEN true
                WHEN dt.sub_type = 'task'
                THEN false
                ELSE NULL
            END as "is_completed",
            d."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields"
        FROM TopItems t
        INNER JOIN "Document" d ON d.id = t.id
        LEFT JOIN document_sub_type dt ON dt.document_id = d.id
        LEFT JOIN entity_properties ep_status
            ON dt.sub_type = 'task'
            AND ep_status.entity_id = d.id
            AND ep_status.entity_type = 'TASK'
            AND ep_status.property_definition_id = $7
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = d.id AND uh."itemType" = 'document' AND uh."userId" = $1
        LEFT JOIN LATERAL (
            SELECT b.id
            FROM "DocumentBom" b
            WHERE b."documentId" = d.id
            ORDER BY b."createdAt" DESC
            LIMIT 1
        ) db ON true
        LEFT JOIN LATERAL (
            SELECT i.id, i.sha
            FROM "DocumentInstance" i
            WHERE i."documentId" = d.id
            ORDER BY i."updatedAt" DESC
            LIMIT 1
        ) di ON true
        WHERE t.item_type = 'document'
"#;

static CHAT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'chat' as "item_type",
            c.id as "id",
            NULL as "document_version_id",
            c."userId" as "user_id",
            c.name as "name",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            NULL::jsonb as "appearance",
            c."createdAt"::timestamptz as "created_at",
            c."updatedAt"::timestamptz as "updated_at",
            c."projectId" as "project_id",
            c."isPersistent" as "is_persistent",
            c.model as "model",
            NULL as "sha",
            NULL as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            t.sort_ts as "sort_ts",
            t.sort_key as "sort_key",
            NULL as "is_completed",
            c."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields"
        FROM TopItems t
        INNER JOIN "Chat" c ON c.id = t.id
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = c.id AND uh."itemType" = 'chat' AND uh."userId" = $1
        WHERE t.item_type = 'chat'
"#;

static PROJECT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'project' as "item_type",
            p.id as "id",
            NULL as "document_version_id",
            p."userId" as "user_id",
            p.name as "name",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            i.appearance as "appearance",
            p."createdAt"::timestamptz as "created_at",
            p."updatedAt"::timestamptz as "updated_at",
            p."parentId" as "project_id",
            NULL as "is_persistent",
            NULL::text as "model",
            NULL as "sha",
            NULL as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            t.sort_ts as "sort_ts",
            t.sort_key as "sort_key",
            NULL as "is_completed",
            p."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            CASE
                WHEN p.initiative_id IS NOT NULL THEN jsonb_build_object('initiativeId', p.initiative_id)
                ELSE NULL
            END as "drive_fields"
        FROM TopItems t
        INNER JOIN "Project" p ON p.id = t.id
        LEFT JOIN initiative i ON i.id = p.initiative_id
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = p.id
            AND uh."itemType" = 'project'
            AND uh."userId" = $1
        WHERE t.item_type = 'project'
"#;

static INITIATIVE_DETAIL_CLAUSE: &str = include_str!("dynamic/initiative_detail.sql");

static DATABASE_ROW_DETAIL_CLAUSE: &str = include_str!("dynamic/database_row_detail.sql");

static DATABASE_DETAIL_CLAUSE: &str = include_str!("dynamic/database_detail.sql");

static FORM_DETAIL_CLAUSE: &str = include_str!("dynamic/form_detail.sql");

// -- Grouped detail clauses: join from GroupedItems, include group columns --

static GROUPED_DOCUMENT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'document' as "item_type",
            d.id as "id",
            CAST(COALESCE(di.id, db.id) as TEXT) as "document_version_id",
            d.owner as "user_id",
            d.name as "name",
            d."branchedFromId" as "branched_from_id",
            d."branchedFromVersionId" as "branched_from_version_id",
            d."documentFamilyId" as "document_family_id",
            d."fileType" as "file_type",
            d.appearance as "appearance",
            d."createdAt"::timestamptz as "created_at",
            d."updatedAt"::timestamptz as "updated_at",
            d."projectId" as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            di.sha as "sha",
            dt.sub_type as "sub_type",
            EXISTS (
                SELECT 1
                FROM document_email de
                WHERE de.document_id = d.id
            ) as "is_email_attachment",
            (
                dt.sub_type IS DISTINCT FROM 'task'
                OR EXISTS (
                    SELECT 1
                    FROM entity_properties ep_assignees_projection
                    WHERE ep_assignees_projection.entity_id = d.id
                        AND ep_assignees_projection.entity_type = 'TASK'
                        AND ep_assignees_projection.property_definition_id = $8
                        AND ep_assignees_projection.values->'value' @> jsonb_build_array(
                            jsonb_build_object('entity_id', $1)
                        )
                )
            ) as "is_important",
            ARRAY(
                SELECT status_option_id::uuid
                FROM jsonb_array_elements_text(
                    CASE
                        WHEN jsonb_typeof(ep_status.values->'value') = 'array'
                        THEN ep_status.values->'value'
                        ELSE '[]'::jsonb
                    END
                ) AS status_option_id
            ) || ARRAY_REMOVE(ARRAY[ep_status.status_source_option_id], NULL) || ARRAY(
                -- Until its catalog's repoint, a built-in reads as the catalog's copy:
                -- one probe of the per-owner source index (LIMIT 1 keeps it a probe).
                SELECT copy.id
                FROM task_catalog_bindings binding
                CROSS JOIN LATERAL (
                    SELECT own.id FROM property_options own
                    WHERE own.source_option_id = (ep_status.values->'value'->>0)::uuid
                        AND COALESCE(own.owner_user_id, '') = CASE WHEN binding.scope_kind = 'personal'
                            THEN COALESCE(binding.user_id, '') ELSE '' END
                        AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            = CASE WHEN binding.scope_kind = 'team'
                            THEN COALESCE(binding.team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            ELSE '00000000-0000-0000-0000-000000000000'::uuid END
                    LIMIT 1
                ) copy
                WHERE binding.document_id = d.id
                    AND ep_status.status_source_option_id IS NULL
            ) as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            CASE
                WHEN dt.sub_type = 'task'
                    AND ep_status.status_option_group = $6
                THEN true
                WHEN dt.sub_type = 'task'
                THEN false
                ELSE NULL
            END as "is_completed",
            d."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        INNER JOIN "Document" d ON d.id = gi.id
        LEFT JOIN document_sub_type dt ON dt.document_id = d.id
        LEFT JOIN entity_properties ep_status
            ON dt.sub_type = 'task'
            AND ep_status.entity_id = d.id
            AND ep_status.entity_type = 'TASK'
            AND ep_status.property_definition_id = $7
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = d.id AND uh."itemType" = 'document' AND uh."userId" = $1
        LEFT JOIN LATERAL (
            SELECT b.id
            FROM "DocumentBom" b
            WHERE b."documentId" = d.id
            ORDER BY b."createdAt" DESC
            LIMIT 1
        ) db ON true
        LEFT JOIN LATERAL (
            SELECT i.id, i.sha
            FROM "DocumentInstance" i
            WHERE i."documentId" = d.id
            ORDER BY i."updatedAt" DESC
            LIMIT 1
        ) di ON true
        WHERE gi.item_type = 'document'
"#;

static GROUPED_CHAT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'chat' as "item_type",
            c.id as "id",
            NULL::text as "document_version_id",
            c."userId" as "user_id",
            c.name as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            NULL::jsonb as "appearance",
            c."createdAt"::timestamptz as "created_at",
            c."updatedAt"::timestamptz as "updated_at",
            c."projectId" as "project_id",
            c."isPersistent" as "is_persistent",
            c.model as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            NULL::boolean as "is_completed",
            c."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        INNER JOIN "Chat" c ON c.id = gi.id
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = c.id AND uh."itemType" = 'chat' AND uh."userId" = $1
        WHERE gi.item_type = 'chat'
"#;

static GROUPED_PROJECT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'project' as "item_type",
            p.id as "id",
            NULL::text as "document_version_id",
            p."userId" as "user_id",
            p.name as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            i.appearance as "appearance",
            p."createdAt"::timestamptz as "created_at",
            p."updatedAt"::timestamptz as "updated_at",
            p."parentId" as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            NULL::boolean as "is_completed",
            p."deletedAt"::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            CASE
                WHEN p.initiative_id IS NOT NULL THEN jsonb_build_object('initiativeId', p.initiative_id)
                ELSE NULL
            END as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        INNER JOIN "Project" p ON p.id = gi.id
        LEFT JOIN initiative i ON i.id = p.initiative_id
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = p.id
            AND uh."itemType" = 'project'
            AND uh."userId" = $1
        WHERE gi.item_type = 'project'
"#;

static GROUPED_INITIATIVE_DETAIL_CLAUSE: &str =
    include_str!("dynamic/initiative_grouped_detail.sql");

static GROUPED_DATABASE_DETAIL_CLAUSE: &str = include_str!("dynamic/database_grouped_detail.sql");

static GROUPED_FORM_DETAIL_CLAUSE: &str = include_str!("dynamic/form_grouped_detail.sql");

static GROUPED_DATABASE_ROW_DETAIL_CLAUSE: &str =
    include_str!("dynamic/database_row_grouped_detail.sql");

static GROUPED_CALENDAR_EVENT_DETAIL_CLAUSE: &str = r#"
        SELECT
            'calendar_event' as "item_type",
            event.id::text as "id",
            NULL::text as "document_version_id",
            event.owner_id as "user_id",
            event.title as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            NULL::jsonb as "appearance",
            event.created_at as "created_at",
            event.updated_at as "updated_at",
            NULL::text as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            NULL::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            NULL::boolean as "is_completed",
            NULL::timestamptz as "deleted_at",
            jsonb_build_object(
                'id', event.id,
                'ownerId', event.owner_id,
                'icalUid', event.ical_uid,
                'title', event.title,
                'description', event.description,
                'location', event.location,
                'status', event.status,
                'visibility', event.visibility,
                'transparency', event.transparency,
                'time', CASE
                    WHEN event.starts_at IS NOT NULL THEN jsonb_build_object(
                        'kind', 'timed',
                        'startsAt', event.starts_at,
                        'endsAt', event.ends_at,
                        'timeZone', event.time_zone
                    )
                    ELSE jsonb_build_object(
                        'kind', 'allDay',
                        'startDate', event.start_date,
                        'endDate', event.end_date
                    )
                END,
                'organizerEmail', event.organizer_email,
                'organizerName', event.organizer_name,
                'conferenceUrl', event.conference_url,
                'conferenceProvider', event.conference_provider,
                'isReadOnly', event.is_read_only,
                'createdAt', event.created_at,
                'updatedAt', event.updated_at,
                'lastReminderFiredAt', event.last_reminder_fired_at,
                'extra', NULL
            ) as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        INNER JOIN calendar_events event ON event.id::text = gi.id
        WHERE gi.item_type = 'calendar_event'
"#;

static GROUPED_EMPTY_COMBINED_CLAUSE: &str = r#"
        SELECT
            'document' as "item_type",
            NULL::text as "id",
            NULL::text as "document_version_id",
            NULL::text as "user_id",
            NULL::text as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            NULL::jsonb as "appearance",
            NULL::timestamptz as "created_at",
            NULL::timestamptz as "updated_at",
            NULL::text as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            NULL::timestamptz as "viewed_at",
            NULL::timestamptz as "sort_ts",
            0::double precision as "sort_key",
            NULL::boolean as "is_completed",
            NULL::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            NULL::jsonb as "drive_fields",
            NULL::text as "group_key",
            NULL::double precision as "group_order",
            NULL::bigint as "group_total_count",
            NULL::bigint as "row_in_group"
        WHERE false
"#;

pub(in crate::pg_soup_repo) fn build_notification_exists_clause(
    entity_id_sql: &str,
    entity_type: &str,
    predicate_sql: &str,
) -> String {
    format!(
        r#"EXISTS (
            SELECT 1
            FROM notification n
            JOIN user_notification un ON un.notification_id = n.id
            WHERE un.user_id = $1
              AND un.deleted_at IS NULL
              AND n.event_item_type = '{entity_type}'
              AND n.event_item_id = ({entity_id_sql})::text
              AND {predicate_sql}
        )"#
    )
}

pub(in crate::pg_soup_repo) fn build_notification_state_clause(
    entity_id_sql: &str,
    entity_type: &str,
    state: item_filters::NotificationState,
) -> String {
    build_notification_exists_clause(
        entity_id_sql,
        entity_type,
        NotificationPredicate::state(state).sql(),
    )
}

// A union of exact states for one EXISTS predicate. Do not intersect these on
// AND: separate literals may be witnessed by different notification rows. A
// conjunction folds only when one side implies the other, since the narrower
// side's witness row satisfies both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct NotificationPredicate(u8);

impl NotificationPredicate {
    pub(in crate::pg_soup_repo) fn state(state: item_filters::NotificationState) -> Self {
        use item_filters::NotificationState::*;
        Self(match state {
            Unseen => 1,
            Seen => 2,
            Done => 4,
        })
    }

    /// Whether every row matching `self` also matches `other`.
    fn implies(self, other: Self) -> bool {
        self.0 & other.0 == self.0
    }

    pub(in crate::pg_soup_repo) fn sql(self) -> &'static str {
        match self.0 {
            1 => "un.state = 'unseen'",
            2 => "un.state = 'seen'",
            3 => "un.state IN ('unseen', 'seen')",
            4 => "un.state = 'done'",
            5 => "un.state IN ('unseen', 'done')",
            6 => "un.state IN ('seen', 'done')",
            7 => "TRUE",
            _ => "FALSE",
        }
    }
}

fn expr_contains_notification<T>(
    expr: &Expr<T>,
    notification_predicate: impl Fn(&T) -> Option<NotificationPredicate> + Copy,
) -> bool {
    match expr {
        Expr::And(a, b) | Expr::Or(a, b) => {
            expr_contains_notification(a, notification_predicate)
                || expr_contains_notification(b, notification_predicate)
        }
        Expr::Not(a) => expr_contains_notification(a, notification_predicate),
        Expr::Literal(lit) => notification_predicate(lit).is_some(),
    }
}

fn clone_expr<T: Clone>(expr: &Expr<T>) -> Expr<T> {
    match expr {
        Expr::And(a, b) => Expr::and(clone_expr(a), clone_expr(b)),
        Expr::Or(a, b) => Expr::or(clone_expr(a), clone_expr(b)),
        Expr::Not(a) => Expr::is_not(clone_expr(a)),
        Expr::Literal(lit) => Expr::val(lit.clone()),
    }
}

/// Push NOT down to the literals (De Morgan), eliminating double negation.
/// Valid under SQL three-valued logic (De Morgan holds in Kleene logic), so
/// this never changes which rows match. The payoff is plan quality: Postgres
/// only turns *syntactically* top-level `NOT EXISTS (...)` conjuncts into
/// anti-joins — a `NOT (EXISTS a OR EXISTS b)` stays a per-row SubPlan
/// filter, which both costs more and wrecks the row estimates that
/// join-order choice depends on.
fn push_not_inward<T: Clone>(expr: &Expr<T>, negated: bool) -> Expr<T> {
    match expr {
        Expr::Not(inner) => push_not_inward(inner, !negated),
        Expr::And(a, b) => {
            let (a, b) = (push_not_inward(a, negated), push_not_inward(b, negated));
            if negated {
                Expr::or(a, b)
            } else {
                Expr::and(a, b)
            }
        }
        Expr::Or(a, b) => {
            let (a, b) = (push_not_inward(a, negated), push_not_inward(b, negated));
            if negated {
                Expr::and(a, b)
            } else {
                Expr::or(a, b)
            }
        }
        Expr::Literal(lit) => {
            let lit = Expr::val(lit.clone());
            if negated { Expr::is_not(lit) } else { lit }
        }
    }
}

/// Splits one notification-state predicate off the top-level conjunction of
/// `expr`, returning it with whatever remains of the tree, so the query can
/// drive from the viewer's notifications instead of probing them per row.
/// `None` when the tree has no such conjunct that is equivalent to the whole
/// tree's notification constraint (NOT, a notification literal under OR with
/// other predicates, or two conjuncts neither of which implies the other).
pub(in crate::pg_soup_repo) fn strip_notification_conjunction<T: Clone>(
    expr: &Expr<T>,
    notification_predicate: impl Fn(&T) -> Option<NotificationPredicate> + Copy,
) -> Option<(NotificationPredicate, Option<Expr<T>>)> {
    match expr {
        Expr::Literal(lit) => notification_predicate(lit).map(|pred| (pred, None)),
        Expr::And(a, b) => {
            let left = strip_notification_conjunction(a, notification_predicate);
            let right = strip_notification_conjunction(b, notification_predicate);
            match (left, right) {
                (Some((left_pred, left_expr)), Some((right_pred, right_expr)))
                    if left_pred.implies(right_pred) || right_pred.implies(left_pred) =>
                {
                    // The client's unread feed asks for `(unseen OR seen) AND
                    // unseen`: the narrower side's witness row is also one for
                    // the wider side, so only the narrower predicate remains.
                    let pred = if left_pred.implies(right_pred) {
                        left_pred
                    } else {
                        right_pred
                    };
                    let stripped = match (left_expr, right_expr) {
                        (Some(left), Some(right)) => Some(Expr::and(left, right)),
                        (Some(expr), None) | (None, Some(expr)) => Some(expr),
                        (None, None) => None,
                    };
                    Some((pred, stripped))
                }
                (Some((pred, left_expr)), None)
                    if !expr_contains_notification(b, notification_predicate) =>
                {
                    let right_expr = clone_expr(b);
                    Some((
                        pred,
                        Some(match left_expr {
                            Some(left_expr) => Expr::and(left_expr, right_expr),
                            None => right_expr,
                        }),
                    ))
                }
                (None, Some((pred, right_expr)))
                    if !expr_contains_notification(a, notification_predicate) =>
                {
                    let left_expr = clone_expr(a);
                    Some((
                        pred,
                        Some(match right_expr {
                            Some(right_expr) => Expr::and(left_expr, right_expr),
                            None => left_expr,
                        }),
                    ))
                }
                _ => None,
            }
        }
        Expr::Or(a, b) => {
            match (
                strip_notification_conjunction(a, notification_predicate),
                strip_notification_conjunction(b, notification_predicate),
            ) {
                (Some((a, None)), Some((b, None))) => {
                    Some((NotificationPredicate(a.0 | b.0), None))
                }
                _ => None,
            }
        }
        Expr::Not(_) => None,
    }
}

fn build_notification_items_cte(
    builder: &mut QueryBuilder<'_, Postgres>,
    predicate: NotificationPredicate,
    item_types: &[&str],
) {
    if item_types.is_empty() {
        return;
    }
    let item_types = item_types
        .iter()
        .map(|item_type| format!("'{item_type}'"))
        .collect::<Vec<_>>()
        .join(", ");
    // NOT MATERIALIZED: the set is small (a user's active notifications) and
    // inlining it lets estimates flow into the arm joins, so the planner can
    // drive an arm from the notification side instead of nested-looping the
    // full accessible corpus against it (the materialized fence defaulted the
    // CTE estimate to ~1 row, which picked a join-filter nested loop that
    // compared every accessible item against every notification).
    builder.push(format!(
        r#"NotificationItems AS NOT MATERIALIZED (
        SELECT DISTINCT n.event_item_type, n.event_item_id
        FROM user_notification un
        JOIN notification n ON n.id = un.notification_id
        WHERE un.user_id = $1
          AND un.deleted_at IS NULL
          AND {}
          AND n.event_item_type IN ({item_types})
    ),
"#,
        predicate.sql()
    ));
}

fn build_notification_join(entity_alias: &str, item_type: &str) -> String {
    format!(
        r#"                INNER JOIN NotificationItems ni_{item_type}
                    ON ni_{item_type}.event_item_type = '{item_type}'
                    AND ni_{item_type}.event_item_id = {entity_alias}.id::text
"#
    )
}

// Reads no `$6` so the touched-by-me page can reuse it with its own bind positions.
fn build_task_include_cbm_atm_nc_clause() -> String {
    r#"(
        dt.sub_type = 'task'
        AND d.owner = $1
        AND ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1))
        AND ep_status.status_option_group IS DISTINCT FROM 'completed'
    )"#
    .to_owned()
}

/// NULL-safe equality for nullable columns: FALSE (not UNKNOWN) on NULL, so
/// `NOT` includes NULL rows — e.g. root projects under a negated `pid` filter.
fn nullable_eq(col: &str, val: impl std::fmt::Display) -> String {
    format!("({col} = '{val}' AND {col} IS NOT NULL)")
}

fn date_predicate(col: &str, lit: &DateLiteral) -> String {
    match lit {
        DateLiteral::GreaterThan(dt) => format!("{col} > '{}'::timestamptz", dt.to_rfc3339()),
        DateLiteral::LessThan(dt) => format!("{col} < '{}'::timestamptz", dt.to_rfc3339()),
        DateLiteral::GreaterThanOrEqual(dt) => {
            format!("{col} >= '{}'::timestamptz", dt.to_rfc3339())
        }
        DateLiteral::LessThanOrEqual(dt) => format!("{col} <= '{}'::timestamptz", dt.to_rfc3339()),
    }
}

/// Result of stripping a top-level [`ShareSource`] conjunct from an arm filter
/// so the arm can narrow its driving source-id array directly instead of scanning
/// all sources and post-filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StrippedShareSource {
    Direct,
    TeamOrChannel,
    /// Both `Direct` and `TeamOrChannel` were required simultaneously; since the
    /// sets are disjoint, no item can match.
    Contradiction,
}

fn strip_share_source_conjunction<T: Clone>(
    expr: &Expr<T>,
    extract: impl Fn(&T) -> Option<ShareSource> + Copy,
) -> Option<(StrippedShareSource, Option<Expr<T>>)> {
    match expr {
        Expr::Literal(lit) => extract(lit).map(|source| {
            (
                match source {
                    ShareSource::Direct => StrippedShareSource::Direct,
                    ShareSource::TeamOrChannel => StrippedShareSource::TeamOrChannel,
                },
                None,
            )
        }),
        Expr::And(a, b) => {
            let left = strip_share_source_conjunction(a, extract);
            let right = strip_share_source_conjunction(b, extract);
            match (left, right) {
                (Some((left_ss, left_expr)), Some((right_ss, right_expr))) => {
                    let combined = match (left_ss, right_ss) {
                        (StrippedShareSource::Contradiction, _)
                        | (_, StrippedShareSource::Contradiction) => {
                            StrippedShareSource::Contradiction
                        }
                        (StrippedShareSource::Direct, StrippedShareSource::Direct) => {
                            StrippedShareSource::Direct
                        }
                        (
                            StrippedShareSource::TeamOrChannel,
                            StrippedShareSource::TeamOrChannel,
                        ) => StrippedShareSource::TeamOrChannel,
                        _ => StrippedShareSource::Contradiction,
                    };
                    let stripped = match (left_expr, right_expr) {
                        (Some(left), Some(right)) => Some(Expr::and(left, right)),
                        (Some(expr), None) | (None, Some(expr)) => Some(expr),
                        (None, None) => None,
                    };
                    Some((combined, stripped))
                }
                (Some((ss, left_expr)), None)
                    if !expr_contains_share_source(b, |lit| extract(lit).is_some()) =>
                {
                    let right_expr = clone_expr(b);
                    Some((
                        ss,
                        Some(match left_expr {
                            Some(left_expr) => Expr::and(left_expr, right_expr),
                            None => right_expr,
                        }),
                    ))
                }
                (None, Some((ss, right_expr)))
                    if !expr_contains_share_source(a, |lit| extract(lit).is_some()) =>
                {
                    let left_expr = clone_expr(a);
                    Some((
                        ss,
                        Some(match right_expr {
                            Some(right_expr) => Expr::and(left_expr, right_expr),
                            None => left_expr,
                        }),
                    ))
                }
                _ => None,
            }
        }
        Expr::Or(_, _) | Expr::Not(_) => None,
    }
}

/// Resolves the `(driving_source_slot, exclude_source_slot)` pair for an arm
/// after stripping any top-level [`ShareSource`] conjunct.
fn arm_source_slots(
    stripped: Option<StrippedShareSource>,
    all_slot: usize,
    slots: Option<ShareSourceSlots>,
) -> (usize, Option<ExcludedSources>) {
    match (stripped, slots) {
        (Some(StrippedShareSource::Direct), Some(slots)) => (slots.direct, None),
        (Some(StrippedShareSource::TeamOrChannel), Some(slots)) => {
            (slots.team_or_channel, Some(ExcludedSources(slots.direct)))
        }
        _ => (all_slot, None),
    }
}

/// Fenced per-entity anti-check on `entity_access` using native UUID equality
/// against `entity_access_entity_id_entity_type_idx` and `array_position` so
/// each candidate performs one index descent instead of one per excluded source.
fn fenced_entity_access_exclude(
    uuid_id_sql: &str,
    entity_type: &str,
    excluded: ExcludedSources,
) -> String {
    format!(
        r#"NOT EXISTS (
                    SELECT 1 FROM (
                        SELECT 1
                        FROM entity_access ea_ex
                        WHERE ea_ex.entity_id = {uuid_id_sql}
                          AND ea_ex.entity_type = '{entity_type}'
                          AND array_position({excluded}::text[], ea_ex.source_id) IS NOT NULL
                        LIMIT 1
                    ) direct_grant
                )"#
    )
}

/// Renders a [`ShareSource`] literal on an arm whose id column is a `uuid`
/// (databases, forms) as a semi-join on the viewer's grants of that source:
/// `idx_entity_access_source_type_entity_plain` reads only those grants, so
/// the work follows the viewer's grants on this kind, as the arm's access
/// gate does, not one probe per candidate before the page limit. The arrays
/// are bound whenever a filter names a share source
/// ([`filter_uses_share_source`]); without them it matches nothing.
fn uuid_share_source_sql(
    uuid_id_sql: &str,
    entity_type: &str,
    source: ShareSource,
    slots: Option<ShareSourceSlots>,
) -> String {
    let Some(slots) = slots else {
        return "FALSE".to_owned();
    };
    let granted_through = |slot: usize| {
        format!(
            r#"{uuid_id_sql} IN (
                    SELECT ea_ss.entity_id FROM entity_access ea_ss
                    WHERE ea_ss.source_id = ANY(${slot}::text[])
                        AND ea_ss.entity_type = '{entity_type}'
                )"#
        )
    };
    match source {
        ShareSource::Direct => granted_through(slots.direct),
        ShareSource::TeamOrChannel => format!(
            "({} AND NOT {})",
            granted_through(slots.team_or_channel),
            granted_through(slots.direct)
        ),
    }
}

/// Renders a [`ShareSource`] literal inside a boolean expression (e.g. under OR/NOT,
/// or in candidate-gate queries without bound share-source arrays).
fn share_source_literal_sql(
    entity_id_sql: &str,
    entity_type: &str,
    source: ShareSource,
    slots: Option<ShareSourceSlots>,
) -> String {
    if let Some(slots) = slots {
        let direct_exists = format!(
            r#"EXISTS (
                SELECT 1 FROM (
                    SELECT 1 FROM entity_access ea_ss
                    WHERE ea_ss.entity_id::text = {entity_id_sql}
                      AND ea_ss.entity_type = '{entity_type}'
                      AND array_position(${direct}::text[], ea_ss.source_id) IS NOT NULL
                    LIMIT 1
                ) direct_match
            )"#,
            direct = slots.direct,
        );
        return match source {
            ShareSource::Direct => direct_exists,
            ShareSource::TeamOrChannel => format!(
                r#"(EXISTS (
                    SELECT 1 FROM (
                        SELECT 1 FROM entity_access ea_ss
                        WHERE ea_ss.entity_id::text = {entity_id_sql}
                          AND ea_ss.entity_type = '{entity_type}'
                          AND array_position(${team_or_channel}::text[], ea_ss.source_id) IS NOT NULL
                        LIMIT 1
                    ) tc_match
                ) AND NOT {direct_exists})"#,
                team_or_channel = slots.team_or_channel,
            ),
        };
    }

    // Self-contained fallback for candidate-gate queries (touched/notified) that
    // bind only `$1` (viewer user id) without separate share-source arrays.
    let direct_exists = format!(
        r#"EXISTS (
            SELECT 1 FROM entity_access ea_ss
            WHERE ea_ss.entity_id::text = {entity_id_sql}
              AND ea_ss.entity_type = '{entity_type}'
              AND (
                  ea_ss.source_id = $1
                  OR EXISTS (
                      SELECT 1
                      FROM comms_channel_participants cp
                      JOIN comms_channels ch ON ch.id = cp.channel_id
                      WHERE cp.user_id = $1
                        AND cp.left_at IS NULL
                        AND ch.channel_type = 'direct_message'
                        AND cp.channel_id::text = ea_ss.source_id
                  )
              )
            {PER_CANDIDATE}
        )"#
    );
    match source {
        ShareSource::Direct => direct_exists,
        ShareSource::TeamOrChannel => format!(
            r#"(EXISTS (
                SELECT 1 FROM entity_access ea_ss
                WHERE ea_ss.entity_id::text = {entity_id_sql}
                  AND ea_ss.entity_type = '{entity_type}'
                  AND (
                      EXISTS (
                          SELECT 1 FROM team_user tu
                          WHERE tu.user_id = $1
                            AND tu.team_id::text = ea_ss.source_id
                      )
                      OR EXISTS (
                          SELECT 1
                          FROM comms_channel_participants cp
                          JOIN comms_channels ch ON ch.id = cp.channel_id
                          WHERE cp.user_id = $1
                            AND cp.left_at IS NULL
                            AND ch.channel_type <> 'direct_message'
                            AND cp.channel_id::text = ea_ss.source_id
                      )
                  )
                {PER_CANDIDATE}
            ) AND NOT {direct_exists})"#
        ),
    }
}

/// Renders the document filter as ` AND ...` against the `d` alias.
/// `id_arrays` binds its runs of document ids as arrays (see
/// [`document_ids`]); without it every id renders inline, for queries with no
/// free parameter slots.
pub(in crate::pg_soup_repo) fn build_document_filter(
    ast: Option<&Expr<DocumentLiteral>>,
    id_arrays: Option<&mut DocumentIdArrays>,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let expr = push_not_inward(expr, false);
    let literal_sql = |literal| document_literal_sql(literal, share_source_slots);
    let formatting = match id_arrays {
        Some(id_arrays) => document_ids::render(&expr, id_arrays, literal_sql),
        None => expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
            filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
            filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
            filter_ast::ExprFrame::Literal(literal) => literal_sql(literal),
        }),
    };
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

/// The value `document_literal_sql` renders `literal` as when it renders a constant.
pub(in crate::pg_soup_repo) fn document_literal_constant(
    literal: &DocumentLiteral,
) -> Option<bool> {
    match literal {
        DocumentLiteral::IncludeCbmAtmNc(false) => Some(true),
        DocumentLiteral::CrmAssociated(_) => Some(false),
        DocumentLiteral::FileType(_)
        | DocumentLiteral::Id(_)
        | DocumentLiteral::ProjectId(_)
        | DocumentLiteral::Owner(_)
        | DocumentLiteral::Importance(_)
        | DocumentLiteral::NotificationState(_)
        | DocumentLiteral::IncludeCbmAtmNc(true)
        | DocumentLiteral::SubType(_)
        | DocumentLiteral::IsEmailAttachment(_)
        | DocumentLiteral::CreatedAt(_)
        | DocumentLiteral::UpdatedAt(_)
        | DocumentLiteral::Property(_)
        | DocumentLiteral::EmailAttachmentParticipant(_)
        | DocumentLiteral::NameContains(_)
        | DocumentLiteral::ShareSource(_) => None,
    }
}

fn document_literal_sql(
    literal: DocumentLiteral,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    match literal {
        DocumentLiteral::FileType(f) => {
            format!(r#"d."fileType" = '{f}'"#)
        }
        DocumentLiteral::Id(i) => format!("d.id = '{i}'"),
        DocumentLiteral::ProjectId(p) => nullable_eq(r#"d."projectId""#, p),
        DocumentLiteral::Owner(o) => {
            format!("d.owner = {}", sql_string_literal(&o.principal_id()))
        }
        DocumentLiteral::Importance(true) => {
            // "Important" documents: non-tasks OR tasks where user is an assignee
            r#"(
                dt.sub_type IS NULL
                OR dt.sub_type != 'task'
                OR ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1))
            )"#
                .to_string()
        }
        // DocumentLiteral::Importance(false) => String::new()
        DocumentLiteral::Importance(false) => {
            // "Unimportant" documents: tasks where user is NOT an assignee
            r#"(
                dt.sub_type = 'task'
                -- special null handling for jsonb column
                AND (ep_assignees.values = 'null'
                OR NOT ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1)))
            )"#
                .to_string()
        }
        DocumentLiteral::NotificationState(state) => {
            build_notification_state_clause("d.id", "document", state)
        }
        DocumentLiteral::IncludeCbmAtmNc(true) => build_task_include_cbm_atm_nc_clause(),
        // false is equivalent to disabled/no-op. Rendered as TRUE (not an
        // empty string): an empty operand inside And/Or/Not produces invalid
        // SQL like `( AND x)` or `(NOT )`, and TRUE also gives NOT the right
        // meaning (a disabled predicate matches everything, its negation
        // nothing).
        DocumentLiteral::IncludeCbmAtmNc(false) => "TRUE".to_string(),
        // EXISTS instead of a predicate on the LEFT-JOINed `dt` alias: this
        // keeps the top clause free of the join when only SubType literals
        // are present, and `NOT (EXISTS ...)` becomes a plannable anti-join
        // (the old `(dt.sub_type IS NOT NULL AND ...)` OR-shape collapsed row
        // estimates to ~1 on broad arms, picking pathological nested loops).
        DocumentLiteral::SubType(st) => {
            format!(
                "EXISTS (SELECT 1 FROM document_sub_type dst_f WHERE dst_f.document_id = d.id AND dst_f.sub_type = '{st}')"
            )
        }
        DocumentLiteral::IsEmailAttachment(true) => {
            r#"EXISTS(SELECT 1 FROM document_email WHERE document_id = d.id)"#.to_string()
        }
        DocumentLiteral::IsEmailAttachment(false) => {
            r#"NOT EXISTS(SELECT 1 FROM document_email WHERE document_id = d.id)"#.to_string()
        }
        DocumentLiteral::CreatedAt(lit) => date_predicate(r#"d."createdAt""#, &lit),
        DocumentLiteral::UpdatedAt(lit) => date_predicate(r#"d."updatedAt""#, &lit),
        DocumentLiteral::Property(lit) => {
            property_literal_predicate(&lit, "d.id", PropertyProbe::Planned)
        }
        DocumentLiteral::EmailAttachmentParticipant(email) => {
            email_attachment_participant_predicate(&email, "d.id")
        }
        DocumentLiteral::NameContains(name) => format!(
            "STRPOS(LOWER(d.name), {}) > 0",
            sql_string_literal(&name.to_lowercase())
        ),
        // The Soup domain replaces CRM associations with the associated
        // document ids before querying, so an unresolved one matches nothing.
        DocumentLiteral::CrmAssociated(_) => "FALSE".to_string(),
        DocumentLiteral::ShareSource(source) => {
            share_source_literal_sql("d.id", "document", source, share_source_slots)
        }
    }
}

/// Matches documents uploaded from an email attachment whose message was sent
/// by, or addressed to, an address matching `email`, through an attachment the
/// message does not show inline (an inline signature image is not a file the
/// people exchanged). An attachment whose fact is not computed yet counts as
/// not inline.
fn email_attachment_participant_predicate(email: &Email, document_id_sql: &str) -> String {
    let address_predicate = match email {
        Email::Complete(address) => format!(
            "LOWER(c.email_address) = {}",
            sql_string_literal(&address.0.as_ref().to_lowercase())
        ),
        Email::Domain(domain) => format!(
            "LOWER(SPLIT_PART(c.email_address, '@', 2)) = {}",
            sql_string_literal(&domain.to_lowercase())
        ),
        Email::Partial(fragment) => format!(
            "STRPOS(LOWER(c.email_address), {}) > 0",
            sql_string_literal(&fragment.to_lowercase())
        ),
    };
    format!(
        r#"EXISTS (
            SELECT 1
            FROM document_email de
            JOIN email_attachments ea ON ea.id = de.email_attachment_id
                AND ea.shown_inline IS NOT TRUE
            JOIN email_messages m ON m.id = ea.message_id
            JOIN LATERAL (
                SELECT m.from_contact_id AS contact_id
                UNION ALL
                SELECT r.contact_id FROM email_message_recipients r WHERE r.message_id = m.id
            ) participant ON TRUE
            JOIN email_contacts c ON c.id = participant.contact_id
            WHERE de.document_id = {document_id_sql}
            AND {address_predicate}
        )"#
    )
}

/// A single-quoted SQL string literal with embedded quotes doubled. Used for
/// every caller-supplied string these bind-free builders inline: the calendar
/// filter's statuses and attendee/organizer emails, and the owner principals,
/// none of which are constrained to the shape of the uuids the sibling
/// builders inline.
fn sql_string_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Renders the calendar-event filter bind-free: in the hand-numbered grouped
/// query, `push_bind` placeholders would start at `$1` and collide with the
/// positionally-bound user id. The notification clauses reference `$1` as the
/// requesting user, which both this query and `cursor_soup` guarantee.
fn build_calendar_event_filter(ast: Option<&Expr<CalendarEventLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let expr = push_not_inward(expr, false);
    let formatting = expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::Id(id)) => {
            format!("event.id = '{id}'")
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::Status(status)) => {
            format!("event.status = {}", sql_string_literal(&status))
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::StartsBefore(value)) => {
            format!(
                "COALESCE(event.starts_at, event.start_date::timestamp AT TIME ZONE 'UTC') < '{}'::timestamptz",
                value.to_rfc3339()
            )
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::EndsAfter(value)) => {
            format!(
                "COALESCE(event.ends_at, event.end_date::timestamp AT TIME ZONE 'UTC') > '{}'::timestamptz",
                value.to_rfc3339()
            )
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::Attendee(email)) => {
            format!(
                "EXISTS (SELECT 1 FROM calendar_event_attendees attendee \
                 WHERE attendee.event_id = event.id AND attendee.email = lower({}))",
                sql_string_literal(&email)
            )
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::Organizer(email)) => {
            format!(
                "lower(event.organizer_email) = lower({})",
                sql_string_literal(&email)
            )
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::NotificationState(state)) => {
            build_notification_state_clause("event.id", "calendar_event", state)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

/// The value `build_chat_filter` renders `literal` as when it renders a constant.
pub(in crate::pg_soup_repo) fn chat_literal_constant(literal: &ChatLiteral) -> Option<bool> {
    match literal {
        ChatLiteral::Role(_) => Some(true),
        ChatLiteral::Importance(important) => Some(*important),
        ChatLiteral::ProjectId(_)
        | ChatLiteral::ChatId(_)
        | ChatLiteral::Owner(_)
        | ChatLiteral::NotificationState(_)
        | ChatLiteral::CreatedAt(_)
        | ChatLiteral::UpdatedAt(_) => None,
    }
}

pub(in crate::pg_soup_repo) fn build_chat_filter(ast: Option<&Expr<ChatLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let expr = push_not_inward(expr, false);
    let formatting = expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
        filter_ast::ExprFrame::Literal(ChatLiteral::ProjectId(p)) => {
            nullable_eq(r#"c."projectId""#, p)
        }
        // todo? I'm not sure what a chat role filter looks like.
        // No-op literals render as TRUE, not an empty string — an empty
        // operand inside And/Or/Not produces invalid SQL like `( AND x)`.
        filter_ast::ExprFrame::Literal(ChatLiteral::Role(_r)) => "TRUE".to_string(),
        filter_ast::ExprFrame::Literal(ChatLiteral::ChatId(i)) => format!("c.id = '{i}'"),
        filter_ast::ExprFrame::Literal(ChatLiteral::Owner(o)) => {
            format!(r#"c."userId" = {}"#, sql_string_literal(&o.principal_id()))
        }
        // all chats are important
        filter_ast::ExprFrame::Literal(ChatLiteral::Importance(true)) => "TRUE".to_string(),
        // all chats are important, so if importance is false, exclude them
        filter_ast::ExprFrame::Literal(ChatLiteral::Importance(false)) => "1=0".to_string(),
        filter_ast::ExprFrame::Literal(ChatLiteral::NotificationState(state)) => {
            build_notification_state_clause("c.id", "chat", state)
        }
        filter_ast::ExprFrame::Literal(ChatLiteral::CreatedAt(lit)) => {
            date_predicate(r#"c."createdAt""#, &lit)
        }
        filter_ast::ExprFrame::Literal(ChatLiteral::UpdatedAt(lit)) => {
            date_predicate(r#"c."updatedAt""#, &lit)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

/// The value `build_project_filter` renders `literal` as when it renders a constant.
pub(in crate::pg_soup_repo) fn project_literal_constant(literal: &ProjectLiteral) -> Option<bool> {
    match literal {
        ProjectLiteral::Importance(important) => Some(*important),
        ProjectLiteral::ProjectId(_)
        | ProjectLiteral::ProjectIdSelf(_)
        | ProjectLiteral::Owner(_)
        | ProjectLiteral::NotificationState(_)
        | ProjectLiteral::CreatedAt(_)
        | ProjectLiteral::UpdatedAt(_)
        | ProjectLiteral::ShareSource(_) => None,
    }
}

pub(in crate::pg_soup_repo) fn build_project_filter(
    ast: Option<&Expr<ProjectLiteral>>,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let expr = push_not_inward(expr, false);
    let formatting = expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
        filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectId(p)) => {
            nullable_eq(r#"p."parentId""#, p)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectIdSelf(p)) => {
            format!(r#"p.id = '{p}'"#)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::Owner(o)) => {
            format!(r#"p."userId" = {}"#, sql_string_literal(&o.principal_id()))
        }
        // all projects are important; TRUE (not empty) keeps the literal
        // valid SQL inside And/Or/Not.
        filter_ast::ExprFrame::Literal(ProjectLiteral::Importance(true)) => "TRUE".to_string(),
        // all projects are important, so if importance is false, exclude them
        filter_ast::ExprFrame::Literal(ProjectLiteral::Importance(false)) => "1=0".to_string(),
        filter_ast::ExprFrame::Literal(ProjectLiteral::NotificationState(state)) => {
            build_notification_state_clause("p.id", "project", state)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::CreatedAt(lit)) => {
            date_predicate(r#"p."createdAt""#, &lit)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::UpdatedAt(lit)) => {
            date_predicate(r#"p."updatedAt""#, &lit)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::ShareSource(source)) => {
            share_source_literal_sql("p.id", "project", source, share_source_slots)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

pub(in crate::pg_soup_repo) fn build_properties_filter(
    ast: Option<&Expr<PropertiesLiteral>>,
    entity_id_sql: &str,
) -> String {
    build_probed_properties_filter(ast, entity_id_sql, PropertyProbe::Planned)
}

/// How a property `EXISTS` reaches `entity_properties`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PropertyProbe {
    /// Postgres may turn the `EXISTS` into a semi-join, such as a bitmap over
    /// every row the property's partial index holds, which suits a broad arm.
    Planned,
    /// One lookup per candidate, behind an `OFFSET` fence: for an id-bounded
    /// arm, whose candidates are far fewer than the property's rows.
    PerCandidate,
}

impl PropertyProbe {
    /// Ends the `EXISTS` subquery: nothing, or the fence.
    fn fence(self) -> String {
        match self {
            Self::Planned => String::new(),
            Self::PerCandidate => format!(" {PER_CANDIDATE}"),
        }
    }
}

fn build_probed_properties_filter(
    ast: Option<&Expr<PropertiesLiteral>>,
    entity_id_sql: &str,
    probe: PropertyProbe,
) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let formatting = property_filter::predicate(expr, entity_id_sql, probe);
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

/// `date_value` within `[start, end)`, either bound open when absent; a missing
/// date matches no range, and neither does a range that ends before it starts.
fn date_in_range(
    date_value: &str,
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
) -> String {
    if let (Some(start), Some(end)) = (start, end)
        && start > end
    {
        return "FALSE".to_owned();
    }
    let bound = |at: Option<DateTime<Utc>>| {
        at.map_or_else(
            || "NULL".to_owned(),
            |at| format!("'{}'::timestamptz", at.to_rfc3339()),
        )
    };
    format!(
        "{date_value} <@ tstzrange({}, {}, '[)')",
        bound(start),
        bound(end)
    )
}

/// An EXISTS check that the entity identified by `entity_id_sql` has a
/// property value matching `literal`.
fn property_literal_predicate(
    literal: &PropertiesLiteral,
    entity_id_sql: &str,
    probe: PropertyProbe,
) -> String {
    let PropertiesLiteral {
        property_definition_id,
        entity_type,
        value,
    } = literal;
    let value_predicate = match value {
        // A built-in Status option also matches its catalog copies, and a
        // copy the built-in its catalog's tasks still hold.
        PropertyMatchValue::SelectOption(option_id)
            if *property_definition_id == SystemPropertyKey::STATUS_UUID =>
        {
            property_filter::status_option_matches(&format!("'{option_id}'"))
        }
        PropertyMatchValue::SelectOption(option_id) => {
            format!("ep_prop.values->'value' ? '{option_id}'")
        }
        PropertyMatchValue::EntityRef(entity_id) => {
            format!(
                "ep_prop.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', '{entity_id}'))"
            )
        }
        // Only Status options have a group, stored with each Status value.
        PropertyMatchValue::OptionGroup(group)
            if *property_definition_id == SystemPropertyKey::STATUS_UUID =>
        {
            format!("ep_prop.status_option_group = '{group}'")
        }
        PropertyMatchValue::OptionGroup(_) => "FALSE".to_owned(),
        PropertyMatchValue::DateRange(range) => {
            let whole_days_in = zone_of(range.whole_days_in.as_ref());
            let date_value = property_date_expression("ep_prop", whole_days_in);
            if whole_days_in.is_some() {
                // Reading whole days in a zone costs several casts per row, so
                // the value is read once, against one range.
                date_in_range(&date_value, range.start, range.end)
            } else {
                let mut predicates = vec![format!("{date_value} IS NOT NULL")];
                if let Some(start) = range.start {
                    predicates.push(format!(
                        "{date_value} >= '{}'::timestamptz",
                        start.to_rfc3339()
                    ));
                }
                if let Some(end) = range.end {
                    predicates.push(format!(
                        "{date_value} < '{}'::timestamptz",
                        end.to_rfc3339()
                    ));
                }
                predicates.join(" AND ")
            }
        }
    };
    let entity_type_clause = match entity_type {
        Some(et) => format!("AND ep_prop.entity_type = '{et}'"),
        None => String::new(),
    };
    // An option's rows are every entity that holds it, across all viewers, and
    // Postgres estimates them ~100x low: planned as a semi-join, the Tasks list
    // read every task in the database with the option, as the `?|` form in
    // `option_membership_predicate` once did. Probe it per candidate, on every arm.
    let probe = match value {
        PropertyMatchValue::SelectOption(_) | PropertyMatchValue::OptionGroup(_) => {
            PropertyProbe::PerCandidate
        }
        PropertyMatchValue::EntityRef(_) | PropertyMatchValue::DateRange(_) => probe,
    };
    match probe {
        PropertyProbe::Planned => format!(
            r#"EXISTS (
            SELECT 1 FROM entity_properties ep_prop
            WHERE ep_prop.entity_id = {entity_id_sql}
            {entity_type_clause}
            AND ep_prop.property_definition_id = '{property_definition_id}'
            AND {value_predicate}
        )"#
        ),
        PropertyProbe::PerCandidate => per_candidate_property_exists(
            entity_id_sql,
            &entity_type_clause,
            *property_definition_id,
            &value_predicate,
        ),
    }
}

/// One candidate's property row, read by its key behind a fence, then tested.
/// A fence only after the value test still lets Postgres answer that test from
/// the property's GIN index: when it overestimated `entity_properties`, it
/// planned each probe as a `BitmapAnd` with the status index, which read every
/// task holding the option, once per candidate (11 s for 3,000 tasks). Behind
/// the inner fence only the row's key can choose an index; the outer one keeps
/// the `EXISTS` a per-candidate subplan.
fn per_candidate_property_exists(
    entity_id_sql: &str,
    entity_type_clause: &str,
    property_definition_id: Uuid,
    value_predicate: &str,
) -> String {
    format!(
        r#"EXISTS (
            SELECT 1 FROM (
                SELECT ep_prop.entity_id, ep_prop.values, ep_prop.status_source_option_id, ep_prop.status_option_group FROM entity_properties ep_prop
                WHERE ep_prop.entity_id = {entity_id_sql}
                {entity_type_clause}
                AND ep_prop.property_definition_id = '{property_definition_id}'
                {PER_CANDIDATE}
            ) ep_prop
            WHERE {value_predicate} {PER_CANDIDATE}
        )"#
    )
}

/// Prove that every matching document belongs to the task property namespace.
fn document_filter_is_task_only(ast: Option<&Expr<DocumentLiteral>>) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(DocumentLiteral::SubType(DocumentSubType::Task)) => true,
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

pub(in crate::pg_soup_repo) fn document_filter_needs_task_property_joins(
    ast: Option<&Expr<DocumentLiteral>>,
) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
            filter_ast::ExprFrame::Not(a) => a,
            filter_ast::ExprFrame::Literal(DocumentLiteral::Importance(_))
            | filter_ast::ExprFrame::Literal(DocumentLiteral::IncludeCbmAtmNc(true)) => true,
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

pub(in crate::pg_soup_repo) fn properties_filter_can_apply_to(
    ast: Option<&Expr<PropertiesLiteral>>,
    entity_types: &[PropertyEntityType],
) -> bool {
    ast.is_none_or(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a && b,
            filter_ast::ExprFrame::Or(a, b) => a || b,
            // Be conservative: NOT can turn an inapplicable predicate into a match.
            filter_ast::ExprFrame::Not(_) => true,
            filter_ast::ExprFrame::Literal(PropertiesLiteral { entity_type, .. }) => {
                entity_type.is_none_or(|entity_type| entity_types.contains(&entity_type))
            }
        })
    })
}

pub(in crate::pg_soup_repo) fn chat_filter_is_impossible(ast: Option<&Expr<ChatLiteral>>) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(ChatLiteral::ChatId(id)) => id.is_nil(),
            filter_ast::ExprFrame::Literal(ChatLiteral::Importance(false)) => true,
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

pub(in crate::pg_soup_repo) fn document_filter_is_impossible(
    ast: Option<&Expr<DocumentLiteral>>,
) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(DocumentLiteral::Id(id)) => id.is_nil(),
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

pub(in crate::pg_soup_repo) fn project_filter_is_impossible(
    ast: Option<&Expr<ProjectLiteral>>,
) -> bool {
    project_filter_never_matches(ast, false)
}

/// Whether a project filter can match no project. With `nil_parent`, a parent
/// pinned to the nil id counts too: `parentId` references `Project(id)`, and
/// no project has the nil id.
fn project_filter_never_matches(ast: Option<&Expr<ProjectLiteral>>, nil_parent: bool) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectIdSelf(id)) => id.is_nil(),
            filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectId(id)) => {
                nil_parent && id.is_nil()
            }
            filter_ast::ExprFrame::Literal(ProjectLiteral::Importance(false)) => true,
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

pub(in crate::pg_soup_repo) fn calendar_event_filter_is_impossible(
    ast: Option<&Expr<CalendarEventLiteral>>,
) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(CalendarEventLiteral::Id(id)) => id.is_nil(),
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

/// The union arms a dynamic query reads for a filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DynamicArms {
    documents: bool,
    chats: bool,
    projects: bool,
    initiatives: bool,
    database_rows: bool,
    databases: bool,
    forms: bool,
}

impl DynamicArms {
    fn new(filter_ast: &EntityFilterAst) -> Self {
        let properties = filter_ast.properties_filter.as_deref();
        Self {
            documents: !document_filter_is_impossible(filter_ast.document_filter.as_deref())
                && properties_filter_can_apply_to(
                    properties,
                    &[PropertyEntityType::Document, PropertyEntityType::Task],
                ),
            chats: !chat_filter_is_impossible(filter_ast.chat_filter.as_deref())
                && properties_filter_can_apply_to(properties, &[PropertyEntityType::Chat]),
            projects: !project_filter_is_impossible(filter_ast.project_filter.as_deref())
                && properties_filter_can_apply_to(properties, &[PropertyEntityType::Project]),
            initiatives: initiative_opted_in(filter_ast.initiative_filter.as_deref())
                && properties_filter_can_apply_to(properties, &[PropertyEntityType::Initiative]),
            database_rows: database_row_opted_in(filter_ast.database_row_filter.as_deref())
                && properties_filter_can_apply_to(properties, &[PropertyEntityType::DatabaseRow]),
            // Databases and forms carry no properties: a properties filter
            // keeps them only when an entity with none matches it (a negated
            // tag), as it keeps channels. Their arms render no property
            // predicate.
            databases: database_opted_in(filter_ast.database_filter.as_deref())
                && properties.is_none_or(properties_filter_matches_propertyless),
            forms: form_opted_in(filter_ast.form_filter.as_deref())
                && properties.is_none_or(properties_filter_matches_propertyless),
        }
    }

    /// The arms of a grouped query. Its groups rank and count every row an
    /// arm admits before the group cap applies, so a broad database or form
    /// arm would window all the viewer's grants on every page. Grouped
    /// requests list databases and forms only when the filter names them by
    /// id or folder, until `source_items` holds them.
    fn grouped(filter_ast: &EntityFilterAst) -> Self {
        let arms = Self::new(filter_ast);
        Self {
            databases: arms.databases
                && database_candidates_named(filter_ast.database_filter.as_deref()),
            forms: arms.forms && form_candidates_named(filter_ast.form_filter.as_deref()),
            ..arms
        }
    }

    /// Whether the query can return a row. With no arm, it is a `WHERE false`
    /// placeholder; with only a project arm under the nil parent, it reads no
    /// row either. Callers skip both, and their transaction.
    ///
    /// A nil parent keeps its arm in a union with other live arms. Without
    /// it, the hydration reads `TopItems` once, Postgres inlines the CTE, and
    /// CRM record Files then scanned `document_sub_type` once per page row.
    fn can_match(filter_ast: &EntityFilterAst) -> bool {
        let arms = Self::new(filter_ast);
        arms.documents
            || arms.chats
            || arms.initiatives
            || arms.database_rows
            || arms.databases
            || arms.forms
            || (arms.projects
                && !project_filter_never_matches(filter_ast.project_filter.as_deref(), true))
    }
}

fn push_union_separator(builder: &mut QueryBuilder<'_, Postgres>, needs_separator: &mut bool) {
    if *needs_separator {
        builder.push(" UNION ALL ");
    }
    *needs_separator = true;
}

fn top_sort_expr(alias: &str, sort_method: SimpleSortMethod) -> String {
    match sort_method {
        SimpleSortMethod::ViewedAt => {
            r#"COALESCE(uh."updatedAt", '1970-01-01 00:00:00+00')"#.to_string()
        }
        SimpleSortMethod::ViewedUpdated => {
            format!(r#"COALESCE(uh."updatedAt", {alias}."updatedAt")"#)
        }
        SimpleSortMethod::CreatedAt => format!(r#"{alias}."createdAt""#),
        SimpleSortMethod::UpdatedAt => format!(r#"{alias}."updatedAt""#),
    }
}

fn top_needs_user_history(sort_method: SimpleSortMethod) -> bool {
    matches!(
        sort_method,
        SimpleSortMethod::ViewedAt | SimpleSortMethod::ViewedUpdated
    )
}

/// Per-arm access gate. Semantically identical to the old
/// `AccessibleItems AS MATERIALIZED` CTE + `INNER JOIN` (an item is visible
/// iff at least one `entity_access` row matches one of the user's sources;
/// IN dedupes exactly like the CTE's DISTINCT did), but expressed as a
/// flattenable semi-join so the planner can pick a direction per arm:
/// hash the user's accessible set when the arm is broad, or probe
/// `entity_access` per candidate row (via
/// `idx_entity_access_entity_text_type_source`) when the arm's own filters
/// are selective. The materialized form pinned the worst plan — the whole
/// corpus was computed and probed against the item table on every page.
pub(in crate::pg_soup_repo) fn access_semi_join(id_sql: &str, entity_type: &str) -> String {
    format!(
        r#"{id_sql} IN (
                    SELECT ea.entity_id::text
                    FROM entity_access ea
                    JOIN user_source_ids us ON us.source_id = ea.source_id
                    WHERE ea.entity_type = '{entity_type}'
                )"#
    )
}

/// [`access_semi_join`] over the caller's source ids, bound as a constant
/// array at parameter `source_ids`. Postgres costs the `user_source_ids` join at the average
/// source's grant count, so it planned callers holding hundreds of thousands
/// of grants with one item probe per grant; it estimates the array from
/// `entity_access.source_id` statistics and hashes the grants instead.
///
/// When `excluded` is set (e.g. excluding direct/DM grants when
/// listing team/channel-only shares), the anti-check runs inside the
/// deduplicated `entity_access` set behind an `OFFSET 0` fence so stale table
/// statistics can never push it onto a full scan of the outer item table.
fn bound_access_semi_join(
    id_sql: &str,
    entity_type: &str,
    source_ids: usize,
    excluded: Option<ExcludedSources>,
) -> String {
    if let Some(excluded) = excluded {
        let exclude = fenced_entity_access_exclude("kept.entity_id", entity_type, excluded);
        return format!(
            r#"{id_sql} IN (
                    SELECT kept.entity_id::text
                    FROM (
                        SELECT DISTINCT ea.entity_id
                        FROM entity_access ea
                        WHERE ea.source_id = ANY(${source_ids}::text[])
                            AND ea.entity_type = '{entity_type}'
                        OFFSET 0
                    ) kept
                    WHERE {exclude}
                )"#
        );
    }
    format!(
        r#"{id_sql} IN (
                    SELECT ea.entity_id::text
                    FROM entity_access ea
                    WHERE ea.source_id = ANY(${source_ids}::text[])
                        AND ea.entity_type = '{entity_type}'
                )"#
    )
}

/// The document arm's access gate for a caller whose grants were counted
/// ([`DocumentGrants::Counted`]): the semi-join over their distinct granted
/// ids, with the count as its `LIMIT`. Postgres estimates every source it has
/// no statistics for at the table's average grant count, so a caller with a
/// few hundred channels looked like a holder of hundreds of thousands of
/// grants and got a hash join over a scan of every live document. A constant
/// `LIMIT` is the one estimate Postgres takes as given, so it now plans
/// with the real number: one index probe per granted document for a broad
/// list, the list's own index for a selective one. The `LIMIT` never removes
/// a row: the count read the same grant rows in the same snapshot
/// ([`begin_dynamic_query`]), and there are no more distinct ids than rows.
/// The fence reads the grants by source before the `DISTINCT`; without it,
/// `DISTINCT ... LIMIT` was answered by walking an entity-ordered index over
/// all of `entity_access`.
fn counted_document_access_semi_join(
    source_ids: usize,
    grants: u32,
    excluded: Option<ExcludedSources>,
) -> String {
    if let Some(excluded) = excluded {
        let exclude = fenced_entity_access_exclude("kept.entity_id", "document", excluded);
        return format!(
            r#"d.id IN (
                    SELECT kept.entity_id::text
                    FROM (
                        SELECT DISTINCT held.entity_id
                        FROM (
                            SELECT ea.entity_id
                            FROM entity_access ea
                            WHERE ea.source_id = ANY(${source_ids}::text[])
                                AND ea.entity_type = 'document'
                            OFFSET 0
                        ) held
                        LIMIT {grants}
                    ) kept
                    WHERE {exclude}
                    LIMIT {grants}
                )"#
        );
    }
    format!(
        r#"d.id IN (
                    SELECT DISTINCT held.entity_id::text
                    FROM (
                        SELECT ea.entity_id
                        FROM entity_access ea
                        WHERE ea.source_id = ANY(${source_ids}::text[])
                            AND ea.entity_type = 'document'
                        OFFSET 0
                    ) held
                    LIMIT {grants}
                )"#
    )
}

/// Callers holding at most this many document grants have them counted for
/// [`counted_document_access_semi_join`]. At the limit a broad page costs
/// about half a second warm, one lookup per granted document. Above it, one
/// scan of the live documents can cost less than that many random reads, and
/// the statistics list the sources that hold that many, so the planner
/// chooses. The search lookup (`get_user_accessible_items`) switches at the
/// same count.
const COUNTED_DOCUMENT_GRANTS: u32 = 50_000;

/// How many document grants the caller's sources hold, as far as the
/// document arm's access gate needs to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) enum DocumentGrants {
    /// Not counted: the document arm does not gate on the count
    /// ([`document_arm_gates_on_count`]), or the caller holds more than
    /// [`COUNTED_DOCUMENT_GRANTS`]. Postgres estimates them.
    Estimated,
    /// The grant rows the caller's sources hold, counted in the query's
    /// snapshot.
    Counted(u32),
}

impl DocumentGrants {
    /// Counts the caller's document grants, up to one past
    /// [`COUNTED_DOCUMENT_GRANTS`], when the document arm gates on the count.
    async fn count(
        connection: &mut PgConnection,
        filter: &EntityFilterAst,
        sources: &UserSources,
    ) -> Result<Self, sqlx::Error> {
        if !document_arm_gates_on_count(filter) {
            return Ok(Self::Estimated);
        }
        let stripped = filter.document_filter.as_deref().and_then(|expr| {
            strip_share_source_conjunction(expr, |lit| match lit {
                DocumentLiteral::ShareSource(source) => Some(*source),
                _ => None,
            })
        });
        let source_ids: &[String] = match stripped.as_ref().map(|(ss, _)| *ss) {
            Some(StrippedShareSource::Contradiction) => return Ok(Self::Estimated),
            Some(StrippedShareSource::Direct) => &sources.direct,
            Some(StrippedShareSource::TeamOrChannel) => &sources.team_or_channel,
            None => &sources.all,
        };
        let span = tracing::info_span!(
            "soup.sql.count_document_grants",
            grants = tracing::field::Empty
        );
        let counted = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM (
                SELECT 1
                FROM entity_access ea
                WHERE ea.source_id = ANY($1)
                    AND ea.entity_type = 'document'
                LIMIT $2
            ) held
            "#,
            source_ids,
            i64::from(COUNTED_DOCUMENT_GRANTS) + 1
        )
        .persistent(false)
        .fetch_one(connection)
        .instrument(span.clone())
        .await?;
        span.record("grants", counted);
        Ok(u32::try_from(counted)
            .ok()
            .filter(|&grants| grants <= COUNTED_DOCUMENT_GRANTS)
            .map_or(Self::Estimated, Self::Counted))
    }
}

/// Whether the document arm checks access against the caller's counted
/// grants. It does not when it can return no document, when it checks its
/// named documents after its filters ([`DocumentArmAccess::AfterFilters`]),
/// or when its filter requires a folder or a notification
/// ([`requires_a_folder_or_notification`]).
fn document_arm_gates_on_count(filter: &EntityFilterAst) -> bool {
    let document_filter = filter.document_filter.as_deref();
    DynamicArms::new(filter).documents
        && !names_few_documents(document_filter)
        && !requires_a_folder_or_notification(document_filter)
}

/// Whether every document the filter admits is in a named folder, or has a
/// notification for the caller. Postgres reads those few documents by index
/// first and probes each one's grants, which costs less than reading every
/// grant the caller holds: a folder's page took under a millisecond with the
/// grants estimated, and up to a tenth of a second with them counted.
fn requires_a_folder_or_notification(ast: Option<&Expr<DocumentLiteral>>) -> bool {
    ast.is_some_and(|expr| {
        expr.collapse_frames(|frame: filter_ast::ExprFrame<bool, _>| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(
                DocumentLiteral::ProjectId(_) | DocumentLiteral::NotificationState(_),
            ) => true,
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

/// The most named ids an arm checks access for after its filters. Each
/// survivor costs a few index probes, so the per-candidate form grows with
/// the list while the planned semi-join and property bitmaps do not. CRM
/// scopes measured up to about 2,000 ids. On a filtered task list the two
/// forms read the same warm buffers at 4,000 ids, and the per-candidate form
/// read about 9% more at 8,000.
const MAX_NAMED_CANDIDATES: usize = 4_000;

/// At most how many documents the filter admits when it admits only
/// documents it names by id (a resolved CRM association, or ids passed in),
/// or `None` when it can admit any document.
fn named_document_bound(ast: Option<&Expr<DocumentLiteral>>) -> Option<usize> {
    ast.and_then(|expr| {
        expr.collapse_frames(
            |frame: filter_ast::ExprFrame<Option<usize>, _>| match frame {
                filter_ast::ExprFrame::And(a, b) => match (a, b) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                },
                filter_ast::ExprFrame::Or(a, b) => a.zip(b).map(|(a, b)| a.saturating_add(b)),
                filter_ast::ExprFrame::Not(_) => None,
                filter_ast::ExprFrame::Literal(DocumentLiteral::Id(_)) => Some(1),
                filter_ast::ExprFrame::Literal(_) => None,
            },
        )
    })
}

/// Whether the filter names at most [`MAX_NAMED_CANDIDATES`] documents, and
/// admits no other.
fn names_few_documents(ast: Option<&Expr<DocumentLiteral>>) -> bool {
    named_document_bound(ast).is_some_and(|bound| bound <= MAX_NAMED_CANDIDATES)
}

/// How a document arm gates access. A broad arm keeps a flattenable
/// semi-join: [`counted_document_access_semi_join`] when the caller's grants
/// were counted, [`bound_access_semi_join`] otherwise, so Postgres can hash
/// the caller's grants or probe them per candidate. An arm bounded by at
/// most [`MAX_NAMED_CANDIDATES`] named ids reads its candidates and their
/// own filters behind a fence and probes `entity_access` once per survivor
/// afterwards ([`FencedArm`]). An arm that starts from a
/// [`RequiredPropertyReference`] held by few of its rows ([`ArmGates`]) reads
/// those rows the same way.
#[derive(Clone, Copy)]
enum DocumentArmAccess<'a> {
    Joined,
    Counted(u32),
    AfterFilters,
    AfterReference(ReferencedArm<'a>),
}

impl<'a> DocumentArmAccess<'a> {
    fn new(document_filter: Option<&Expr<DocumentLiteral>>, gates: &'a ArmGates) -> Self {
        if names_few_documents(document_filter) {
            return Self::AfterFilters;
        }
        if let Some(arm) = gates.referenced_arm(ReferenceArm::Documents) {
            return Self::AfterReference(arm);
        }
        match gates.documents {
            DocumentGrants::Counted(grants) => Self::Counted(grants),
            DocumentGrants::Estimated => Self::Joined,
        }
    }

    fn property_probe(self) -> PropertyProbe {
        match self {
            Self::Joined | Self::Counted(_) => PropertyProbe::Planned,
            Self::AfterFilters | Self::AfterReference(_) => PropertyProbe::PerCandidate,
        }
    }

    /// The fence the arm reads behind, when it checks access after its
    /// filters.
    fn fence(
        self,
        page: Page,
        source_ids: usize,
        excluded: Option<ExcludedSources>,
    ) -> Option<FencedArm> {
        let ids = match self {
            Self::Joined | Self::Counted(_) => return None,
            Self::AfterFilters => Ids::Uuid,
            Self::AfterReference(_) => Ids::Text,
        };

        Some(FencedArm {
            alias: "bounded_documents",
            entity_type: "document",
            page,
            ids,
            source_ids,
            excluded,
        })
    }
}

/// How each arm gates access, decided in the query's snapshot before it is
/// built: the document arm's counted grants, and the arms that start from the
/// rows holding a [`RequiredPropertyReference`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct ArmGates {
    documents: DocumentGrants,
    references: Option<ReferencedArms>,
}

impl From<DocumentGrants> for ArmGates {
    fn from(documents: DocumentGrants) -> Self {
        Self {
            documents,
            references: None,
        }
    }
}

impl ArmGates {
    /// Counts the rows that hold the filter's required reference for each arm
    /// the query reads that can start from them, then the caller's document
    /// grants unless the document arm starts from the reference.
    async fn count(
        connection: &mut PgConnection,
        filter: &EntityFilterAst,
        sources: &UserSources,
        grouped: bool,
    ) -> Result<Self, sqlx::Error> {
        let references = match RequiredPropertyReference::required_by(filter) {
            Some(reference) => {
                let arms = referenceable_arms(filter, grouped);
                if arms.is_empty() {
                    None
                } else {
                    Some(reference.count(&mut *connection, &arms).await?)
                }
            }
            None => None,
        };
        let documents = if references
            .as_ref()
            .is_some_and(|references| references.arm(ReferenceArm::Documents).is_some())
        {
            DocumentGrants::Estimated
        } else {
            DocumentGrants::count(connection, filter, sources).await?
        };
        Ok(Self {
            documents,
            references,
        })
    }

    /// Gates every arm that can start from `references` on them, as a test
    /// builds them.
    #[cfg(test)]
    fn referenced(documents: DocumentGrants, references: ReferencedArms) -> Self {
        Self {
            documents,
            references: Some(references),
        }
    }

    /// How `arm` starts from the required reference, when it does.
    fn referenced_arm(&self, arm: ReferenceArm) -> Option<ReferencedArm<'_>> {
        self.references
            .as_ref()
            .and_then(|references| references.arm(arm))
    }
}

/// The arms a query on `filter` reads that may start from its required
/// reference. The document arm does not when it checks its named documents
/// after its filters, or when its filter requires a folder or a notification
/// ([`document_arm_gates_on_count`]): those read few documents already.
fn referenceable_arms(filter: &EntityFilterAst, grouped: bool) -> Vec<ReferenceArm> {
    let arms = if grouped {
        DynamicArms::grouped(filter)
    } else {
        DynamicArms::new(filter)
    };
    let calendar_events = grouped
        && !calendar_event_filter_is_impossible(filter.calendar_event_filter.as_deref())
        && properties_filter_can_apply_to(
            filter.properties_filter.as_deref(),
            &[PropertyEntityType::CalendarEvent],
        );
    [
        (ReferenceArm::Documents, document_arm_gates_on_count(filter)),
        (ReferenceArm::Chats, arms.chats),
        (ReferenceArm::Projects, arms.projects),
        (ReferenceArm::Initiatives, arms.initiatives),
        (ReferenceArm::DatabaseRows, arms.database_rows),
        (ReferenceArm::CalendarEvents, calendar_events),
    ]
    .into_iter()
    .filter_map(|(arm, read)| read.then_some(arm))
    .collect()
}

fn document_top_where_clause(
    sort_method: SimpleSortMethod,
    access: DocumentArmAccess<'_>,
    source_ids: usize,
    excluded: Option<ExcludedSources>,
) -> String {
    let user_history_join = if top_needs_user_history(sort_method) {
        r#"                LEFT JOIN "UserHistory" uh ON uh."itemId" = d.id AND uh."itemType" = 'document' AND uh."userId" = $1
"#
    } else {
        ""
    };
    let access_clause = match access {
        DocumentArmAccess::Joined => format!(
            "\n                AND {}",
            bound_access_semi_join("d.id", "document", source_ids, excluded)
        ),
        DocumentArmAccess::Counted(grants) => format!(
            "\n                AND {}",
            counted_document_access_semi_join(source_ids, grants, excluded)
        ),
        DocumentArmAccess::AfterFilters => String::new(),
        DocumentArmAccess::AfterReference(arm) => {
            format!("\n                AND {}", arm.candidates("d.id", false))
        }
    };
    format!(
        r#"{user_history_join}                WHERE d."deletedAt" IS NULL{access_clause}
"#
    )
}

/// How a chat or project arm gates access: a semi-join on the caller's grants
/// ([`bound_access_semi_join`]), or, when the arm starts from the rows holding
/// its required reference, a probe of `entity_access` for each of those that
/// survives its filters ([`FencedArm`]).
#[derive(Clone, Copy)]
struct ReferencedEntityArm<'a> {
    referenced: Option<ReferencedArm<'a>>,
    /// The arm's table alias in its top clause.
    table_alias: &'static str,
    /// The fenced subquery's alias.
    fence_alias: &'static str,
    entity_type: &'static str,
    source_ids: usize,
    excluded: Option<ExcludedSources>,
}

impl<'a> ReferencedEntityArm<'a> {
    fn chats(gates: &'a ArmGates, source_ids: usize) -> Self {
        Self {
            referenced: gates.referenced_arm(ReferenceArm::Chats),
            table_alias: "c",
            fence_alias: "bounded_chats",
            entity_type: "chat",
            source_ids,
            excluded: None,
        }
    }

    fn projects(gates: &'a ArmGates, source_ids: usize, excluded: Option<ExcludedSources>) -> Self {
        Self {
            referenced: gates.referenced_arm(ReferenceArm::Projects),
            table_alias: "p",
            fence_alias: "bounded_projects",
            entity_type: "project",
            source_ids,
            excluded,
        }
    }

    /// The rows the arm starts from: those the caller's grants name, or those
    /// holding its required reference, whose access [`Self::fence`] probes.
    fn where_clause(self) -> String {
        let table = self.table_alias;
        let id = format!("{table}.id");
        let rows = match self.referenced {
            Some(arm) => arm.candidates(&id, false),
            None => bound_access_semi_join(&id, self.entity_type, self.source_ids, self.excluded),
        };

        format!(
            r#"                WHERE {table}."deletedAt" IS NULL
                AND {rows}
"#
        )
    }

    fn property_probe(self) -> PropertyProbe {
        if self.referenced.is_some() {
            PropertyProbe::PerCandidate
        } else {
            PropertyProbe::Planned
        }
    }

    /// The fence the arm reads behind, when it starts from its required
    /// reference. A referenced row's id is only text.
    fn fence(self, page: Page) -> Option<FencedArm> {
        self.referenced.map(|_| FencedArm {
            alias: self.fence_alias,
            entity_type: self.entity_type,
            page,
            ids: Ids::Text,
            source_ids: self.source_ids,
            excluded: self.excluded,
        })
    }
}

/// Restricts an arm whose access is not a grant on each of its items
/// (initiatives, database rows, calendar events) to the rows holding its
/// required reference, when it starts from them.
fn referenced_candidates(gates: &ArmGates, arm: ReferenceArm, uuid_id_sql: &str) -> String {
    gates.referenced_arm(arm).map_or_else(String::new, |arm| {
        format!(
            "\n                AND {}",
            arm.candidates(uuid_id_sql, true)
        )
    })
}

/// Source scans read up to a page from every source the user holds, where the item tables read
/// each visible item once. Past this many sources × page size the query reads the item tables. A
/// routing threshold fit to the production-scale benchmark, not a bound on rows read.
const SOURCE_SCAN_ROWS: i64 = 5_000;

/// Each source also costs an index descent per kind before it yields a row. The benchmark's users
/// held up to 354 sources; past this many the query reads the item tables.
const SOURCE_SCAN_SOURCES: i64 = 400;

/// What decides whether a page may read `source_items`: asked once, on the page's connection,
/// before any page with a projected arm, and never with the projection disabled.
struct ScanBound {
    /// How many sources `fetch_user_source_ids` returned for the user.
    sources: i64,
    /// Whether the session's time zone is UTC. Projected scans order and bound the stored
    /// `timestamp` values, which order like the item-table path's `timestamptz` casts only
    /// where no daylight-saving jump reorders them.
    utc: bool,
    /// Whether the table is maintained and was backfilled since (`source_items_exact()`). Without
    /// it the table can be empty or stale, so the page reads the item tables: a revoked grant
    /// must not keep listing an item.
    exact: bool,
}

impl ScanBound {
    /// Why a page reading `reads` must read the item tables instead, or `None` when it may read
    /// `source_items`.
    fn fallback(&self, reads: FeedReads, limit: i64) -> Option<ItemTablesReason> {
        if !self.exact {
            return Some(ItemTablesReason::NotExact);
        }
        // Without in-order scans every arm sorts its few matches whole.
        let ordered = reads.ordered?;
        if !self.utc {
            return Some(ItemTablesReason::NotUtc);
        }
        match ordered {
            OrderedScans::Owner => None,
            OrderedScans::Sources if self.sources > SOURCE_SCAN_SOURCES => {
                Some(ItemTablesReason::Sources)
            }
            OrderedScans::Sources if self.sources * limit > SOURCE_SCAN_ROWS => {
                Some(ItemTablesReason::Rows)
            }
            OrderedScans::Sources => None,
        }
    }
}

/// Why a page read documents, chats and projects from the item tables, not `source_items`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum ItemTablesReason {
    /// The projection is off for the viewer.
    Disabled,
    /// `source_items` cannot order the sort (created at, a property, the name).
    Sort,
    /// No arm was projected: the page lists no projectable kind, or no arm's filter lets a
    /// projected scan stop at the page.
    NoArm,
    /// `source_items_exact()` is false: the table is unmaintained or not backfilled since.
    NotExact,
    /// The session's time zone is not UTC and the page reads in-order scans.
    NotUtc,
    /// The viewer holds more than [`SOURCE_SCAN_SOURCES`] sources.
    Sources,
    /// Sources × page size is over [`SOURCE_SCAN_ROWS`].
    Rows,
    /// Grouped pages never read `source_items`.
    Grouped,
}

/// The tables a page's documents, chats and projects came from, recorded on
/// `soup.sql.fetch_decode` so its latency can be compared by route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageRoute {
    /// At least one arm reads `source_items`; `scan_sources` is the source count the bound checked.
    SourceItems {
        reads: FeedReads,
        scan_sources: usize,
    },
    /// Every arm reads its item table. `scan_sources` is set when the bound was checked.
    ItemTables {
        reason: ItemTablesReason,
        scan_sources: Option<usize>,
    },
}

impl PageRoute {
    fn item_tables(reason: ItemTablesReason) -> Self {
        PageRoute::ItemTables {
            reason,
            scan_sources: None,
        }
    }

    /// The span around the page's query: `sources` is every source the viewer holds, `limit` the
    /// page size the caller asked for. Numbers are `i64` so exporters keep them numeric.
    fn fetch_decode_span(self, sources: usize, limit: i64) -> tracing::Span {
        let count = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        let (item_source, reason, reads, scan_sources) = match self {
            PageRoute::SourceItems {
                reads,
                scan_sources,
            } => (
                ItemSource::SourceItems,
                None,
                Some(reads),
                Some(scan_sources),
            ),
            PageRoute::ItemTables {
                reason,
                scan_sources,
            } => (ItemSource::ItemTables, Some(reason), None, scan_sources),
        };
        tracing::info_span!(
            "soup.sql.fetch_decode",
            rows = tracing::field::Empty,
            item_source = <&'static str>::from(item_source),
            item_tables_reason = reason.map(<&'static str>::from),
            ordered_scans = reads.map(|reads| reads.ordered.map_or("none", <&'static str>::from)),
            projected_arms = reads.map(|reads| i64::from(reads.arms)),
            sources = count(sources),
            scan_sources = scan_sources.map(count),
            limit,
        )
    }
}

async fn scan_bound(
    connection: &mut sqlx::PgConnection,
    source_count: usize,
) -> Result<ScanBound, sqlx::Error> {
    let sources = i64::try_from(source_count).unwrap_or(i64::MAX);
    let span = tracing::info_span!(
        "soup.source_items.bound",
        sources,
        utc = tracing::field::Empty,
        exact = tracing::field::Empty
    );
    let state = sqlx::query!(
        r#"SELECT current_setting('TimeZone') IN ('UTC', 'Etc/UTC') AS "utc!",
            source_items_exact() AS "exact!""#
    )
    .fetch_one(connection)
    .instrument(span.clone())
    .await?;
    span.record("utc", state.utc);
    span.record("exact", state.exact);
    Ok(ScanBound {
        sources,
        utc: state.utc,
        exact: state.exact,
    })
}

/// Whether `source_items` can order `sort`.
fn feed_orders(sort: DynamicSort) -> bool {
    matches!(sort, DynamicSort::Timestamp(method) if Feed::serves(method))
}

/// Where `build_query` finds documents, chats and projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum ItemSource {
    /// `source_items`, under every sort it can order.
    SourceItems,
    /// The item tables, which `CreatedAt` always reads.
    ItemTables,
}

/// The flat query over the item tables, as production builds it with the projection disabled.
#[cfg(test)]
fn build_query<'a>(
    filter_ast: &'a EntityFilterAst,
    exclude_frecency: bool,
    sort: DynamicSort,
    gates: impl Into<ArmGates>,
    document_ids: &mut DocumentIdArrays,
) -> QueryBuilder<'a, Postgres> {
    build_query_from(
        filter_ast,
        exclude_frecency,
        sort,
        gates,
        ItemSource::ItemTables,
        "",
        document_ids,
    )
    .0
}

/// The flat query, reading documents, chats and projects from `item_source` where it can.
/// Also returns the in-order scans whose bound the caller must check before running it.
fn build_query_from<'a>(
    filter_ast: &'a EntityFilterAst,
    exclude_frecency: bool,
    sort: DynamicSort,
    gates: impl Into<ArmGates>,
    item_source: ItemSource,
    viewer: &str,
    document_ids: &mut DocumentIdArrays,
) -> (QueryBuilder<'a, Postgres>, Option<FeedReads>) {
    let gates: ArmGates = gates.into();
    let sort_method = sort.timestamp_method();
    let source_ids = source_ids_slot(sort, false);
    let ss_slots = share_source_slots(filter_ast, sort, false);
    let property_sort = matches!(sort, DynamicSort::Property { .. });
    let name_sort = matches!(sort, DynamicSort::Name { .. });

    let DynamicArms {
        documents: mut include_documents,
        chats: include_chats,
        projects: mut include_projects,
        initiatives: include_initiatives,
        database_rows: include_database_rows,
        databases: include_databases,
        forms: include_forms,
    } = DynamicArms::new(filter_ast);

    let document_notification = filter_ast.document_filter.as_deref().and_then(|expr| {
        strip_notification_conjunction(expr, |lit| match lit {
            DocumentLiteral::NotificationState(state) => Some(NotificationPredicate::state(*state)),
            _ => None,
        })
    });
    let chat_notification = filter_ast.chat_filter.as_deref().and_then(|expr| {
        strip_notification_conjunction(expr, |lit| match lit {
            ChatLiteral::NotificationState(state) => Some(NotificationPredicate::state(*state)),
            _ => None,
        })
    });
    let project_notification = filter_ast.project_filter.as_deref().and_then(|expr| {
        strip_notification_conjunction(expr, |lit| match lit {
            ProjectLiteral::NotificationState(state) => Some(NotificationPredicate::state(*state)),
            _ => None,
        })
    });

    let notification_predicates = [
        document_notification.as_ref().map(|(pred, _)| *pred),
        chat_notification.as_ref().map(|(pred, _)| *pred),
        project_notification.as_ref().map(|(pred, _)| *pred),
    ];
    let optimized_notification_predicate = notification_predicates
        .into_iter()
        .flatten()
        .try_fold(None, |acc, pred| match acc {
            Some(acc) if acc != pred => None,
            Some(acc) => Some(Some(acc)),
            None => Some(Some(pred)),
        })
        .flatten();

    let document_filter_after_notif =
        if optimized_notification_predicate.is_some() && document_notification.is_some() {
            document_notification
                .as_ref()
                .and_then(|(_, expr)| expr.as_ref())
        } else {
            filter_ast.document_filter.as_deref()
        };
    let chat_filter = if optimized_notification_predicate.is_some() && chat_notification.is_some() {
        chat_notification
            .as_ref()
            .and_then(|(_, expr)| expr.as_ref())
    } else {
        filter_ast.chat_filter.as_deref()
    };
    let project_filter_after_notif =
        if optimized_notification_predicate.is_some() && project_notification.is_some() {
            project_notification
                .as_ref()
                .and_then(|(_, expr)| expr.as_ref())
        } else {
            filter_ast.project_filter.as_deref()
        };

    let doc_share_source = document_filter_after_notif.and_then(|expr| {
        strip_share_source_conjunction(expr, |lit| match lit {
            DocumentLiteral::ShareSource(source) => Some(*source),
            _ => None,
        })
    });
    let proj_share_source = project_filter_after_notif.and_then(|expr| {
        strip_share_source_conjunction(expr, |lit| match lit {
            ProjectLiteral::ShareSource(source) => Some(*source),
            _ => None,
        })
    });

    if matches!(
        doc_share_source.as_ref().map(|(ss, _)| *ss),
        Some(StrippedShareSource::Contradiction)
    ) {
        include_documents = false;
    }
    if matches!(
        proj_share_source.as_ref().map(|(ss, _)| *ss),
        Some(StrippedShareSource::Contradiction)
    ) {
        include_projects = false;
    }

    let document_filter = match &doc_share_source {
        Some((_, expr)) => expr.as_ref(),
        None => document_filter_after_notif,
    };
    let project_filter = match &proj_share_source {
        Some((_, expr)) => expr.as_ref(),
        None => project_filter_after_notif,
    };
    let (doc_source_ids, doc_exclude_source_ids) = arm_source_slots(
        doc_share_source.as_ref().map(|(ss, _)| *ss),
        source_ids,
        ss_slots,
    );
    let (proj_source_ids, proj_exclude_source_ids) = arm_source_slots(
        proj_share_source.as_ref().map(|(ss, _)| *ss),
        source_ids,
        ss_slots,
    );

    let properties_filter = filter_ast.properties_filter.as_deref();
    // An arm comes from source_items when the projection can order this sort and
    // the arm's filter lets a source scan stop at the page; otherwise it reads its
    // item table, as every arm does with the projection disabled. Building the
    // document arm binds its id arrays, so only the arm the query reads is built.
    let projected = item_source == ItemSource::SourceItems && feed_orders(sort);
    let document_arm = (projected && include_documents)
        .then(|| {
            FeedArm::document(
                document_filter,
                properties_filter,
                optimized_notification_predicate.is_some() && document_notification.is_some(),
                viewer,
                doc_source_ids,
                doc_exclude_source_ids,
                ss_slots,
                document_ids,
            )
        })
        .flatten();
    let chat_arm = (projected && include_chats)
        .then(|| {
            FeedArm::chat(
                chat_filter,
                properties_filter,
                optimized_notification_predicate.is_some() && chat_notification.is_some(),
                source_ids,
            )
        })
        .flatten();
    let project_arm = (projected && include_projects)
        .then(|| {
            FeedArm::project(
                project_filter,
                properties_filter,
                optimized_notification_predicate.is_some() && project_notification.is_some(),
                proj_source_ids,
                proj_exclude_source_ids,
                ss_slots,
            )
        })
        .flatten();
    let documents_from_table = include_documents && document_arm.is_none();
    let chats_from_table = include_chats && chat_arm.is_none();
    let projects_from_table = include_projects && project_arm.is_none();
    let feed = projected
        .then(|| {
            Feed::new(
                sort_method,
                exclude_frecency,
                [document_arm, chat_arm, project_arm].into_iter().flatten(),
            )
        })
        .flatten();

    let mut builder = sqlx::QueryBuilder::new(PREFIX);
    if let Some(predicate) = optimized_notification_predicate {
        let mut item_types = Vec::with_capacity(3);
        if include_documents && document_notification.is_some() {
            item_types.push("document");
        }
        if include_chats && chat_notification.is_some() {
            item_types.push("chat");
        }
        if include_projects && project_notification.is_some() {
            item_types.push("project");
        }
        build_notification_items_cte(&mut builder, predicate, &item_types);
    }
    if let Some(feed) = &feed {
        feed.push_ctes(&mut builder);
    }

    // TopItems CTE: lightweight id + sort_ts with filters, cursor, and limit
    builder.push("TopItems AS (");
    builder.push("SELECT all_items.item_type, all_items.id, all_items.sort_ts, ");
    if name_sort {
        builder.push("all_items.sort_name, ");
    }
    builder.push(sort_key_expression(property_sort));
    builder.push(" AS sort_key FROM (");

    let mut needs_separator = false;

    // Property and name sorts order outside the arms, so a fenced arm reads
    // every row for them.
    let page = if property_sort || name_sort {
        Page::All
    } else {
        Page::Flat
    };

    if let Some(feed) = &feed {
        feed.push_members(&mut builder, &mut needs_separator);
    }

    if documents_from_table {
        push_union_separator(&mut builder, &mut needs_separator);
        // Subtype is needed only for task-property filters or property-sort namespaces.
        let needs_task_property_joins = document_filter_needs_task_property_joins(document_filter);
        let access = DocumentArmAccess::new(document_filter, &gates);
        let fence = access.fence(page, doc_source_ids, doc_exclude_source_ids);
        FencedArm::push(fence, &mut builder, |builder| {
            builder.push(document_top_clause(
                sort_method,
                needs_task_property_joins,
                property_sort,
                name_sort,
                document_filter_is_task_only(document_filter),
            ));
            if optimized_notification_predicate.is_some() && document_notification.is_some() {
                builder.push(build_notification_join("d", "document"));
            }
            if needs_task_property_joins {
                builder.push(DOCUMENT_TASK_PROPERTY_JOINS);
            }
            builder.push(document_top_where_clause(
                sort_method,
                access,
                doc_source_ids,
                doc_exclude_source_ids,
            ));
            builder.push(build_document_filter(
                document_filter,
                Some(document_ids),
                ss_slots,
            ));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "d.id",
                access.property_probe(),
            ));
        });
    }

    if chats_from_table {
        push_union_separator(&mut builder, &mut needs_separator);
        // Chat top clause (lightweight)
        let access = ReferencedEntityArm::chats(&gates, source_ids);
        FencedArm::push(access.fence(page), &mut builder, |builder| {
            builder.push(chat_top_clause(sort_method, property_sort, name_sort));
            if optimized_notification_predicate.is_some() && chat_notification.is_some() {
                builder.push(build_notification_join("c", "chat"));
            }
            builder.push(access.where_clause());
            builder.push(build_chat_filter(chat_filter));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "c.id",
                access.property_probe(),
            ));
        });
    }

    if projects_from_table {
        push_union_separator(&mut builder, &mut needs_separator);
        // Project top clause (lightweight)
        let access =
            ReferencedEntityArm::projects(&gates, proj_source_ids, proj_exclude_source_ids);
        FencedArm::push(access.fence(page), &mut builder, |builder| {
            builder.push(project_top_clause(sort_method, property_sort, name_sort));
            if optimized_notification_predicate.is_some() && project_notification.is_some() {
                builder.push(build_notification_join("p", "project"));
            }
            builder.push(access.where_clause());
            builder.push(build_project_filter(project_filter, ss_slots));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "p.id",
                access.property_probe(),
            ));
        });
    }

    if include_initiatives {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(initiative_top_clause(
            sort_method,
            false,
            property_sort,
            name_sort,
            filter_ast.initiative_filter.as_deref(),
        ));
        builder.push(build_initiative_filter(
            filter_ast.initiative_filter.as_deref(),
        ));
        builder.push(referenced_candidates(
            &gates,
            ReferenceArm::Initiatives,
            "i.id",
        ));
        builder.push(build_properties_filter(
            filter_ast.properties_filter.as_deref(),
            "i.id::text",
        ));
    }

    if include_database_rows {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(database_row_top_clause(
            filter_ast.database_row_filter.as_deref(),
            sort_method,
            false,
            property_sort,
            name_sort,
        ));
        builder.push(build_database_row_filter(
            filter_ast.database_row_filter.as_deref(),
        ));
        builder.push(referenced_candidates(
            &gates,
            ReferenceArm::DatabaseRows,
            "r.id",
        ));
        builder.push(build_properties_filter(
            filter_ast.properties_filter.as_deref(),
            "r.id::text",
        ));
    }

    if include_databases {
        push_union_separator(&mut builder, &mut needs_separator);
        let filter = filter_ast.database_filter.as_deref();
        builder.push(database_top_clause(
            sort_method,
            false,
            property_sort,
            name_sort,
            filter,
        ));
        builder.push(build_database_filter(filter, ss_slots));
    }

    if include_forms {
        push_union_separator(&mut builder, &mut needs_separator);
        let filter = filter_ast.form_filter.as_deref();
        builder.push(form_top_clause(
            sort_method,
            false,
            property_sort,
            name_sort,
            filter,
        ));
        builder.push(build_form_filter(filter, ss_slots));
    }

    if !needs_separator {
        builder.push(
            "SELECT 'document'::text as item_type, NULL::text as id, NULL::timestamptz as sort_ts",
        );
        if property_sort {
            builder.push(", NULL::property_entity_type as property_entity_type");
        }
        if name_sort {
            builder.push(", NULL::text as sort_name");
        }
        builder.push(" WHERE false");
    }

    builder.push(") all_items ");
    builder.push(property_sort_join(sort, 9));

    // Frecency exclusion join (only when exclude_frecency is true)
    if exclude_frecency {
        builder.push(
            r#"LEFT JOIN frecency_aggregates fa
                ON fa.entity_id = all_items.id
                AND fa.entity_type = all_items.item_type
                AND fa.user_id = $1
            WHERE fa.id IS NULL AND ("#,
        );
    } else {
        builder.push("WHERE ");
    }

    // Cursor condition
    if property_sort {
        builder.push(property_keyset(
            sort,
            "property_sort.key",
            10,
            "all_items.sort_ts",
            "all_items.id",
        ));
    } else if name_sort {
        builder.push(name_keyset(
            sort,
            "all_items.sort_name",
            9,
            "all_items.sort_ts",
            "all_items.id",
        ));
    } else {
        // Preserve the deployed timestamp predicate and its tie-breaking order.
        builder.push(format!(
            "(${CURSOR_TIMESTAMP}::timestamptz IS NULL) OR {}",
            follows_cursor("all_items.sort_ts", "all_items.id")
        ));
    }

    if exclude_frecency {
        builder.push(")");
    }

    if property_sort || name_sort {
        builder.push(" ORDER BY ");
        builder.push(page_order(
            sort,
            if name_sort {
                "all_items.sort_name"
            } else {
                "sort_key"
            },
            "all_items.sort_ts",
            "all_items.id",
        ));
        builder.push(" LIMIT $3");
    } else {
        builder.push(" ORDER BY all_items.sort_ts DESC, all_items.id DESC LIMIT $3");
    }
    builder.push("), ");

    // Combined CTE: full detail joins back from TopItems. Keep this in sync
    // with the TopItems branches so task-only/property-specific filters do not
    // pay planning/execution cost for impossible entity types.
    builder.push("Combined AS (");

    let mut needs_separator = false;
    if include_documents {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(DOCUMENT_DETAIL_CLAUSE);
    }
    if include_chats {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(CHAT_DETAIL_CLAUSE);
    }
    if include_projects {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(PROJECT_DETAIL_CLAUSE);
    }
    if include_initiatives {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(INITIATIVE_DETAIL_CLAUSE);
    }
    if include_database_rows {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(DATABASE_ROW_DETAIL_CLAUSE);
    }
    if include_databases {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(DATABASE_DETAIL_CLAUSE);
    }
    if include_forms {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(FORM_DETAIL_CLAUSE);
    }
    if !needs_separator {
        builder.push(
            r#"SELECT
                'document' as "item_type",
                NULL::text as "id",
                NULL::text as "document_version_id",
                NULL::text as "user_id",
                NULL::text as "name",
                NULL::text as "branched_from_id",
                NULL::bigint as "branched_from_version_id",
                NULL::bigint as "document_family_id",
                NULL::text as "file_type",
                NULL::jsonb as "appearance",
                NULL::timestamptz as "created_at",
                NULL::timestamptz as "updated_at",
                NULL::text as "project_id",
                NULL::boolean as "is_persistent",
                NULL::text as "model",
                NULL::text as "sha",
                NULL::document_sub_type_value as "sub_type",
                false as "is_email_attachment",
                false as "is_important",
                ARRAY[]::uuid[] as "status_option_ids",
                NULL::timestamptz as "viewed_at",
                NULL::timestamptz as "sort_ts",
                0::double precision as "sort_key",
                NULL::boolean as "is_completed",
                NULL::timestamptz as "deleted_at",
                NULL::jsonb as "calendar_event",
                NULL::jsonb as "database_row",
                NULL::jsonb as "drive_fields"
            WHERE false"#,
        );
    }
    builder.push(") SELECT * FROM Combined ORDER BY ");
    // Hydrated rows carry each item's own name, which is the expression the
    // page was selected on; `sort_name` is only needed inside `TopItems`.
    builder.push(page_order(
        sort,
        &if name_sort {
            name_sort_key("\"name\"")
        } else {
            "\"sort_key\"".to_owned()
        },
        "\"sort_ts\"",
        "\"id\"",
    ));
    builder.push(" LIMIT $3");

    (builder, feed.as_ref().map(Feed::reads))
}

#[derive(Debug, FromRow)]
struct DocumentRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    document_version_id: String,
    name: String,
    sha: Option<String>,
    file_type: Option<String>,
    document_family_id: Option<i64>,
    branched_from_id: Option<String>,
    branched_from_version_id: Option<i64>,
    project_id: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    viewed_at: Option<DateTime<Utc>>,
    sub_type: Option<DocumentSubType>,
    #[sqlx(default)]
    is_email_attachment: bool,
    #[sqlx(default)]
    is_important: bool,
    #[sqlx(default)]
    status_option_ids: Vec<Uuid>,
    is_completed: Option<bool>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct ChatRow {
    id: String,
    user_id: String,
    name: String,
    model: Option<String>,
    project_id: Option<String>,
    #[sqlx(default)]
    is_persistent: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    viewed_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct ProjectRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    name: String,
    project_id: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    viewed_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
    drive_fields: Option<sqlx::types::Json<ProjectDriveFields>>,
}

/// Folder facts carried by `drive_fields` when a folder backs a user-facing Project.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectDriveFields {
    initiative_id: Uuid,
}

#[derive(Debug, FromRow)]
struct InitiativeRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    name: String,
    project_id: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    viewed_at: Option<DateTime<Utc>>,
    drive_fields: Option<sqlx::types::Json<InitiativeDriveFields>>,
}

/// Initiative folder facts carried by `drive_fields`.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitiativeDriveFields {
    folder_id: String,
}

#[derive(Debug, FromRow)]
struct DatabaseRowRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    database_row: sqlx::types::Json<DatabaseRowPlacement>,
}

#[derive(Debug, FromRow)]
struct DatabaseEntityRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    name: String,
    project_id: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    drive_fields: sqlx::types::Json<DatabaseDriveFields>,
}

/// The database facts no shared column carries, as the detail clauses build them.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseDriveFields {
    is_hidden_in_drive: bool,
}

#[derive(Debug, FromRow)]
struct FormRow {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: String,
    user_id: String,
    name: String,
    project_id: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    drive_fields: sqlx::types::Json<FormDriveFields>,
}

/// The form facts no shared column carries, as the detail clauses build them.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormDriveFields {
    description: String,
    database_id: Uuid,
    table_id: Uuid,
    status: soup_types::form::FormStatus,
    audience: soup_types::form::Audience,
    is_hidden_in_drive: bool,
}

/// Where a row sits, as the detail clauses build it.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DatabaseRowPlacement {
    table_id: Uuid,
    database_id: Uuid,
    title: Option<String>,
    table_name: Option<String>,
    database_name: Option<String>,
    position: String,
    created_by: Option<String>,
}

#[derive(Debug)]
enum SoupRow {
    Document(DocumentRow),
    Chat(ChatRow),
    Project(ProjectRow),
    Initiative(InitiativeRow),
    DatabaseRow(DatabaseRowRow),
    Database(DatabaseEntityRow),
    Form(FormRow),
    CalendarEvent(SoupCalendarEvent<()>),
}

impl<'a> FromRow<'a, PgRow> for SoupRow {
    fn from_row(row: &'a PgRow) -> Result<Self, sqlx::Error> {
        let item_type: &'a str = row.try_get("item_type")?;
        match item_type {
            "document" => Ok(SoupRow::Document(DocumentRow::from_row(row)?)),
            "chat" => Ok(SoupRow::Chat(ChatRow::from_row(row)?)),
            "project" => Ok(SoupRow::Project(ProjectRow::from_row(row)?)),
            "initiative" => Ok(SoupRow::Initiative(InitiativeRow::from_row(row)?)),
            "database_row" => Ok(SoupRow::DatabaseRow(DatabaseRowRow::from_row(row)?)),
            "database" => Ok(SoupRow::Database(DatabaseEntityRow::from_row(row)?)),
            "form" => Ok(SoupRow::Form(FormRow::from_row(row)?)),
            "calendar_event" => {
                let value: serde_json::Value = row.try_get("calendar_event")?;
                let event = serde_json::from_value(value)
                    .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
                Ok(SoupRow::CalendarEvent(event))
            }
            _ => Err(sqlx::Error::TypeNotFound {
                type_name: item_type.to_string(),
            }),
        }
    }
}

impl SoupRow {
    fn document_server_facts(&self) -> Option<SoupDocumentServerFacts> {
        match self {
            Self::Document(row) => Some(SoupDocumentServerFacts {
                is_email_attachment: row.is_email_attachment,
                is_important: row.is_important,
                status_option_ids: row.status_option_ids.clone(),
            }),
            Self::Chat(_)
            | Self::Project(_)
            | Self::Initiative(_)
            | Self::DatabaseRow(_)
            | Self::Database(_)
            | Self::Form(_)
            | Self::CalendarEvent(_) => None,
        }
    }

    fn into_projection_hydration(self) -> Result<SoupProjectionHydration, sqlx::Error> {
        let document_server_facts = self.document_server_facts();
        Ok(SoupProjectionHydration {
            item: self.into_soup_item()?,
            document_server_facts,
            sort_key: None,
        })
    }

    fn into_soup_item(self) -> Result<SoupItem<()>, sqlx::Error> {
        Ok(match self {
            SoupRow::Document(DocumentRow {
                appearance,
                id,
                user_id,
                document_version_id,
                name,
                sha,
                file_type,
                document_family_id,
                branched_from_id,
                branched_from_version_id,
                project_id,
                created_at,
                updated_at,
                viewed_at,
                sub_type,
                is_email_attachment: _,
                is_important: _,
                status_option_ids: _,
                is_completed,
                deleted_at,
            }) => SoupItem::Document(SoupDocument {
                appearance: appearance.map(|value| value.0),
                id: Uuid::parse_str(&id).map_err(type_err)?,
                document_version_id: document_version_id
                    .parse()
                    .map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
                owner_id: Owner::from_principal_str(&user_id).map_err(type_err)?,
                name,
                file_type,
                sha,
                project_id: project_id
                    .as_deref()
                    .map(Uuid::from_str)
                    .transpose()
                    .map_err(type_err)?,
                branched_from_id: branched_from_id
                    .as_deref()
                    .map(Uuid::from_str)
                    .transpose()
                    .map_err(type_err)?,
                branched_from_version_id,
                document_family_id,
                created_at,
                updated_at,
                viewed_at,
                sub_type: SoupDocumentSubType::from_db(sub_type, is_completed),
                deleted_at,
                extra: (),
            }),
            SoupRow::Chat(ChatRow {
                id,
                user_id,
                name,
                model,
                project_id,
                is_persistent,
                created_at,
                updated_at,
                viewed_at,
                deleted_at,
            }) => SoupItem::Chat(SoupChat {
                id: Uuid::parse_str(&id).map_err(type_err)?,
                name,
                model,
                owner_id: Owner::from_principal_str(&user_id).map_err(type_err)?,
                project_id: project_id
                    .as_deref()
                    .map(Uuid::parse_str)
                    .transpose()
                    .map_err(type_err)?,
                is_persistent,
                created_at,
                updated_at,
                viewed_at,
                deleted_at,
                extra: (),
            }),
            SoupRow::Project(ProjectRow {
                appearance,
                id,
                user_id,
                name,
                project_id,
                created_at,
                updated_at,
                viewed_at,
                deleted_at,
                drive_fields,
            }) => SoupItem::Project(SoupProject {
                id: Uuid::parse_str(&id).map_err(type_err)?,
                name,
                owner_id: Owner::from_principal_str(&user_id).map_err(type_err)?,
                parent_id: project_id
                    .as_deref()
                    .map(Uuid::from_str)
                    .transpose()
                    .map_err(type_err)?,
                initiative_id: drive_fields.map(|fields| fields.0.initiative_id),
                appearance: appearance.map(|value| value.0),
                created_at,
                updated_at,
                viewed_at,
                deleted_at,
                extra: (),
            }),
            SoupRow::Initiative(row) => SoupItem::Initiative(SoupInitiative {
                appearance: row.appearance.map(|value| value.0),
                id: row.id.parse().map_err(type_err)?,
                name: row.name,
                owner_id: Owner::from_principal_str(&row.user_id).map_err(type_err)?,
                folder_id: parse_folder_id(row.drive_fields.map(|fields| fields.0.folder_id))?,
                parent_folder_id: parse_folder_id(row.project_id)?,
                created_at: row.created_at,
                updated_at: row.updated_at,
                viewed_at: row.viewed_at,
                extra: (),
            }),
            SoupRow::DatabaseRow(row) => {
                let placement = row.database_row.0;
                SoupItem::DatabaseRow(SoupDatabaseRow {
                    id: row.id.parse().map_err(type_err)?,
                    table_id: placement.table_id,
                    database_id: placement.database_id,
                    title: placement.title,
                    table_name: placement.table_name,
                    database_name: placement.database_name,
                    database_appearance: row.appearance.map(|value| value.0),
                    position: placement.position,
                    owner_id: Owner::from_principal_str(&row.user_id).map_err(type_err)?,
                    created_by: placement.created_by,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    extra: (),
                })
            }
            SoupRow::Database(row) => SoupItem::Database(SoupDatabase {
                id: row.id.parse().map_err(type_err)?,
                name: row.name,
                appearance: row.appearance.map(|value| value.0),
                owner_id: Owner::from_principal_str(&row.user_id).map_err(type_err)?,
                project_id: parse_folder_id(row.project_id)?,
                is_hidden_in_drive: row.drive_fields.0.is_hidden_in_drive,
                created_at: row.created_at,
                updated_at: row.updated_at,
                trashed_at: row.deleted_at,
                extra: (),
            }),
            SoupRow::Form(row) => {
                let fields = row.drive_fields.0;
                SoupItem::Form(SoupForm {
                    id: row.id.parse().map_err(type_err)?,
                    name: row.name,
                    description: fields.description,
                    appearance: row.appearance.map(|value| value.0),
                    owner_id: Owner::from_principal_str(&row.user_id).map_err(type_err)?,
                    database_id: fields.database_id,
                    table_id: fields.table_id,
                    status: fields.status,
                    audience: fields.audience,
                    is_hidden_in_drive: fields.is_hidden_in_drive,
                    project_id: parse_folder_id(row.project_id)?,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    trashed_at: row.deleted_at,
                    extra: (),
                })
            }
            SoupRow::CalendarEvent(event) => SoupItem::CalendarEvent(event),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExpandedDynamicCursorArgs<'a> {
    /// the user for which we are performing the query
    pub user_id: MacroUserIdStr<'a>,
    /// the limit of items we can return
    pub limit: u16,
    /// the Query that we are attempting to perform
    pub cursor: Query<Uuid, DynamicSort, EntityFilterAst>,
    /// whether or not the query should explicitly remove items that DO have
    /// frecency records
    pub exclude_frecency: bool,
}

/// Opens the transaction a dynamic query runs in. A parallel worker costs
/// this query tens of milliseconds to start, so at the default
/// `parallel_setup_cost` callers with a few thousand grants ran twice as slow
/// in parallel; the raised cost keeps parallel plans for the largest callers.
/// Its statements read one snapshot, so the grants [`DocumentGrants::count`]
/// counts are the rows [`counted_document_access_semi_join`] reads.
async fn begin_dynamic_query(db: &PgPool) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut transaction = db
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .instrument(tracing::info_span!(
            "soup.pool.acquire",
            pool_size = db.size(),
            pool_idle = db.num_idle()
        ))
        .await?;
    sqlx::query!("SET LOCAL parallel_setup_cost = 10000")
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// The database and form arms read every grant the viewer holds on their
/// kind before they sort, as `source_items` does not hold them yet, so a
/// page whose query runs either arm runs under a statement timeout.
async fn bound_grant_scans(
    transaction: &mut Transaction<'static, Postgres>,
    arms: &DynamicArms,
) -> Result<(), sqlx::Error> {
    if arms.databases || arms.forms {
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut **transaction)
            .await?;
    }
    Ok(())
}

#[tracing::instrument(err, skip_all, fields(limit = i64::from(args.limit), exclude_frecency = args.exclude_frecency))]
async fn expanded_dynamic_cursor_soup_hydrated(
    db: &PgPool,
    args: ExpandedDynamicCursorArgs<'_>,
    item_source: ItemSource,
) -> Result<Vec<SoupProjectionHydration>, sqlx::Error> {
    let ExpandedDynamicCursorArgs {
        user_id,
        limit,
        cursor,
        exclude_frecency,
    } = args;
    let query_limit = limit as i64;
    let sort_method_str = cursor.sort_method().timestamp_method().to_string();
    let (cursor_id, cursor_position) = cursor.vals();
    let cursor_timestamp = cursor_position.map(|position| position.timestamp());
    let cursor_key = cursor_position.and_then(|position| position.key());
    let cursor_name = cursor_position.and_then(|position| position.name().map(ToOwned::to_owned));
    let cursor_id_str = cursor_id.as_ref().map(|u| u.to_string());
    let status_property_id = SystemPropertyKey::STATUS_UUID;
    let assignees_property_id = SystemPropertyKey::ASSIGNEES_UUID;
    // The Status category that marks a task complete; `$6` in the fixed layout.
    let completed_category = "completed";

    // A filter that pins every arm to nothing (CRM tabs, the pipeline card)
    // would read the caller's sources only to run a query that returns no row.
    if !DynamicArms::can_match(cursor.filter()) {
        return Ok(Vec::new());
    }

    let mut transaction = begin_dynamic_query(db).await?;
    bound_grant_scans(&mut transaction, &DynamicArms::new(cursor.filter())).await?;
    let sources = fetch_user_sources(&mut transaction, user_id.as_ref()).await?;
    let gates = ArmGates::count(&mut transaction, cursor.filter(), &sources, false).await?;
    let uses_share_source = filter_uses_share_source(cursor.filter());
    let first_document_ids =
        first_document_id_slot_for(cursor.filter(), *cursor.sort_method(), false);
    let mut document_ids = DocumentIdArrays::starting_at(first_document_ids);
    let build = |item_source, document_ids: &mut DocumentIdArrays| {
        build_query_from(
            cursor.filter(),
            exclude_frecency,
            *cursor.sort_method(),
            gates.clone(),
            item_source,
            user_id.as_ref(),
            document_ids,
        )
    };
    let (mut builder, feed_reads) = build(item_source, &mut document_ids);
    let route = match feed_reads {
        None if item_source == ItemSource::ItemTables => {
            PageRoute::item_tables(ItemTablesReason::Disabled)
        }
        None if !feed_orders(*cursor.sort_method()) => {
            PageRoute::item_tables(ItemTablesReason::Sort)
        }
        None => PageRoute::item_tables(ItemTablesReason::NoArm),
        Some(reads) => {
            let effective_source_count = effective_scan_source_count(cursor.filter(), &sources);
            match scan_bound(&mut transaction, effective_source_count)
                .await?
                .fallback(reads, query_limit)
            {
                None => PageRoute::SourceItems {
                    reads,
                    scan_sources: effective_source_count,
                },
                Some(reason) => {
                    document_ids = DocumentIdArrays::starting_at(first_document_ids);
                    (builder, _) = build(ItemSource::ItemTables, &mut document_ids);
                    PageRoute::ItemTables {
                        reason,
                        scan_sources: Some(effective_source_count),
                    }
                }
            }
        }
    };
    let mut query = builder
        .build()
        .bind(user_id.as_ref())
        .bind(sort_method_str)
        .bind(query_limit)
        .bind(cursor_timestamp)
        .bind(cursor_id_str)
        .bind(completed_category)
        .bind(status_property_id)
        .bind(assignees_property_id);
    match *cursor.sort_method() {
        DynamicSort::Property {
            property_definition_id,
            ..
        } => {
            query = query.bind(property_definition_id).bind(cursor_key);
        }
        DynamicSort::Name { .. } => {
            query = query.bind(cursor_name);
        }
        DynamicSort::Timestamp(_) => {}
    }
    query = query.bind(&sources.all);
    if uses_share_source {
        query = query.bind(&sources.direct).bind(&sources.team_or_channel);
    }
    for ids in document_ids.into_binds() {
        query = query.bind(ids);
    }
    let query_span = route.fetch_decode_span(sources.all.len(), query_limit);
    let items = query
        // Unnamed statement: the SQL text varies per filter shape and per
        // interpolated literal (dates change daily), so a cached prepared
        // statement is rarely reused but flips to a generic plan after five
        // executions — and the generic plan misestimates the CTEs badly
        // enough to run 10x slower. Planning with the real bind values every
        // time costs ~1ms and keeps the plan stable.
        .persistent(false)
        .try_map(|row| {
            let mut item = SoupRow::from_row(&row)?.into_projection_hydration()?;
            item.sort_key = row.try_get("sort_key")?;
            Ok(item)
        })
        .fetch_all(&mut *transaction)
        .instrument(query_span.clone())
        .await?;
    query_span.record("rows", i64::try_from(items.len()).unwrap_or(i64::MAX));
    drop(query_span);
    transaction.commit().await?;

    Ok(items)
}

/// Execute a flat expanded dynamic query and retain document server facts.
#[tracing::instrument(err, skip_all, fields(limit = i64::from(args.limit), exclude_frecency = args.exclude_frecency))]
pub(crate) async fn expanded_dynamic_cursor_soup_with_projection(
    db: &PgPool,
    args: ExpandedDynamicCursorArgs<'_>,
    source_items_enabled: bool,
) -> Result<Vec<SoupProjectionHydration>, sqlx::Error> {
    let item_source = if source_items_enabled {
        ItemSource::SourceItems
    } else {
        ItemSource::ItemTables
    };
    expanded_dynamic_cursor_soup_hydrated(db, args, item_source).await
}

/// Execute a flat expanded dynamic query on both listing paths, require the same
/// page from each, and return it without projection metadata.
#[cfg(test)]
#[tracing::instrument(err, skip_all, fields(limit = i64::from(args.limit), exclude_frecency = args.exclude_frecency))]
pub(crate) async fn expanded_dynamic_cursor_soup(
    db: &PgPool,
    args: ExpandedDynamicCursorArgs<'_>,
) -> Result<Vec<SoupItem<()>>, sqlx::Error> {
    let item_tables =
        expanded_dynamic_cursor_soup_hydrated(db, args.clone(), ItemSource::ItemTables).await?;
    // The migrations install no maintenance triggers: turn them on and rebuild the projection
    // from what the fixtures wrote, so reads trust it; `crates/search/source_items` tests the triggers.
    sqlx::query!("SELECT source_items_install_triggers()")
        .execute(db)
        .await?;
    let backfill = source_items::backfill::run(db).await?;
    assert!(
        backfill.readable,
        "the projection was not maintained while backfilled"
    );
    let mismatches = source_items::audit::run(db).await?;
    assert!(
        mismatches.is_empty(),
        "source_items drifted: {mismatches:?}"
    );
    let source_items =
        expanded_dynamic_cursor_soup_hydrated(db, args, ItemSource::SourceItems).await?;
    let shown = |page: &[SoupProjectionHydration]| {
        page.iter()
            .map(|hydration| serde_json::to_value(&hydration.item).unwrap())
            .collect::<Vec<_>>()
    };
    // Production reads the item tables unless the projection is enabled, so
    // every query test checks both listings and asserts on the default one.
    assert_eq!(
        shown(&source_items),
        shown(&item_tables),
        "source_items and the item tables listed different pages"
    );
    Ok(item_tables
        .into_iter()
        .map(|hydration| hydration.item)
        .collect())
}

// ============================================================================
// Grouped Query Support
// ============================================================================

/// Arguments for grouped dynamic cursor soup queries.
#[derive(Debug)]
pub struct GroupedDynamicCursorArgs<'a> {
    /// The user for which we are performing the query
    pub user_id: MacroUserIdStr<'a>,
    /// The limit of items we can return
    pub limit: u16,
    /// The Query that we are attempting to perform
    pub cursor: Query<Uuid, DynamicSort, EntityFilterAst>,
    /// Whether or not the query should explicitly remove items that DO have frecency records
    pub exclude_frecency: bool,
    /// Grouping configuration
    pub grouping: GroupingConfig,
}

/// Group metadata fields extracted from grouped query rows.
#[derive(FromRow)]
struct GroupFields {
    group_key: String,
    group_order: Option<f64>,
    group_total_count: i64,
    row_in_group: i64,
    sort_key: Option<f64>,
}

/// Grouped row: reuses SoupRow for item data, adds group metadata.
#[derive(FromRow)]
struct GroupedSoupRow {
    #[sqlx(flatten)]
    item: SoupRow,
    #[sqlx(flatten)]
    group: GroupFields,
}

/// Legacy initial grouped queries return ten items per group.
const PER_GROUP_LIMIT: i32 = 10;

/// Build the GroupedItems CTE based on the grouping configuration.
/// Returns the entity_type value to bind at $10, if property grouping with entity_type filter.
fn build_grouped_items_cte(
    builder: &mut QueryBuilder<'_, Postgres>,
    grouping: &GroupingConfig,
    sort: DynamicSort,
) -> Option<String> {
    let date_expression = date_range_group_expression(grouping);
    let select_expr =
        date_expression.unwrap_or_else(|| group_select_expr(&grouping.field).into_owned());
    builder.push("GroupedItems AS (SELECT t.*, (");
    builder.push(&select_expr);
    builder.push(") as group_key, ");
    let group_order = if matches!(grouping.field, GroupByField::Property { .. }) {
        property_value_sql(
            "ep_group",
            "NULL::uuid",
            "ep_group.data_type",
            "ep_group.val",
            "po_group",
            None,
        )
        .group_order
    } else {
        "NULL::double precision".to_string()
    };
    builder.push(group_order);
    builder.push(" AS group_order, COUNT(*) OVER (PARTITION BY ");
    builder.push(&select_expr);
    builder.push(") as group_total_count, ROW_NUMBER() OVER (PARTITION BY ");
    builder.push(&select_expr);
    match sort {
        DynamicSort::Property { .. } | DynamicSort::Name { .. } => {
            let key = match sort {
                DynamicSort::Name { .. } => "t.sort_name",
                _ => "t.sort_key",
            };
            builder.push(" ORDER BY ");
            builder.push(page_order(sort, key, "t.sort_ts", "t.id"));
            builder.push(") as row_in_group FROM TopItems t ");
        }
        DynamicSort::Timestamp(_) => {
            builder.push(" ORDER BY t.sort_ts DESC, t.id DESC) as row_in_group FROM TopItems t ");
        }
    }
    let bind = if let Some(GroupJoinClause {
        sql,
        entity_type_bind,
    }) = group_join_clause(&grouping.field)
    {
        builder.push(sql);
        let property_definition_id = match &grouping.field {
            GroupByField::Property {
                property_definition_id,
                ..
            } => Some(*property_definition_id),
            GroupByField::Project => Some(SystemPropertyKey::PROJECT_UUID),
            _ => None,
        };
        if let Some(property_definition_id) = property_definition_id {
            // By key: the definition's options hold every catalog's Status
            // options. A copy's built-in names its group.
            builder.push(format!(
                " LEFT JOIN property_options po_group ON po_group.id = {option_id} AND po_group.property_definition_id = '{property_definition_id}' LEFT JOIN property_options po_group_source ON po_group_source.id = po_group.source_option_id ",
                option_id = option_id_sql("ep_group.val#>>'{}'"),
            ));
        }
        entity_type_bind
    } else {
        None
    };
    if grouping.group_key.is_some() {
        builder.push(" WHERE (");
        builder.push(&select_expr);
        builder.push(") = $9 ");
    }
    builder.push("), FilteredGroupedItems AS (SELECT * FROM GroupedItems WHERE ");
    match sort {
        DynamicSort::Property { .. } => {
            builder.push(property_keyset(sort, "sort_key", 12, "sort_ts", "id"));
        }
        DynamicSort::Name { .. } => {
            builder.push(name_keyset(sort, "sort_name", 11, "sort_ts", "id"));
        }
        DynamicSort::Timestamp(_) => {
            builder.push(timestamp_keyset("sort_ts", "id"));
        }
    }
    if grouping.group_key.is_none() {
        builder.push(" AND row_in_group <= ");
        builder.push(
            grouping
                .per_group_limit
                .unwrap_or(PER_GROUP_LIMIT as u32)
                .clamp(1, 500)
                .to_string(),
        );
    } else {
        // One group's next page: the window already ranked it, so cut it here
        // and hydrate only the page, not every row after the cursor.
        builder.push(" ORDER BY row_in_group LIMIT $3");
    }
    builder.push("), ");
    bind
}

/// Worst-case source count across the active arms of a projected `source_items`
/// scan: a `Direct`-only query counts only direct sources (`self` + DMs), so a
/// caller in hundreds of channels still uses the fast `source_items` scan.
fn effective_scan_source_count(filter_ast: &EntityFilterAst, sources: &UserSources) -> usize {
    let arms = DynamicArms::new(filter_ast);
    let mut max_sources = 0usize;
    if arms.documents {
        let stripped = filter_ast.document_filter.as_deref().and_then(|expr| {
            strip_share_source_conjunction(expr, |lit| match lit {
                DocumentLiteral::ShareSource(source) => Some(*source),
                _ => None,
            })
        });
        let count = match stripped.map(|(ss, _)| ss) {
            Some(StrippedShareSource::Direct) => sources.direct.len(),
            Some(StrippedShareSource::TeamOrChannel) => sources.team_or_channel.len(),
            Some(StrippedShareSource::Contradiction) => 0,
            None => sources.all.len(),
        };
        max_sources = max_sources.max(count);
    }
    if arms.chats {
        max_sources = max_sources.max(sources.all.len());
    }
    if arms.projects {
        let stripped = filter_ast.project_filter.as_deref().and_then(|expr| {
            strip_share_source_conjunction(expr, |lit| match lit {
                ProjectLiteral::ShareSource(source) => Some(*source),
                _ => None,
            })
        });
        let count = match stripped.map(|(ss, _)| ss) {
            Some(StrippedShareSource::Direct) => sources.direct.len(),
            Some(StrippedShareSource::TeamOrChannel) => sources.team_or_channel.len(),
            Some(StrippedShareSource::Contradiction) => 0,
            None => sources.all.len(),
        };
        max_sources = max_sources.max(count);
    }
    max_sources
}

/// Build the grouped query with grouping CTE.
/// Returns (QueryBuilder, entity_type_bind) where entity_type_bind is Some when
/// property grouping with entity_type filter is used (bind at $10).
fn build_grouped_query<'a>(
    filter_ast: &'a EntityFilterAst,
    exclude_frecency: bool,
    grouping: &'a GroupingConfig,
    sort: DynamicSort,
    gates: impl Into<ArmGates>,
    document_ids: &mut DocumentIdArrays,
) -> (QueryBuilder<'a, Postgres>, Option<String>) {
    let gates: ArmGates = gates.into();
    let sort_method = sort.timestamp_method();
    let source_ids = source_ids_slot(sort, true);
    let ss_slots = share_source_slots(filter_ast, sort, true);
    let property_sort = matches!(sort, DynamicSort::Property { .. });
    let name_sort = matches!(sort, DynamicSort::Name { .. });
    let mut builder = sqlx::QueryBuilder::new(PREFIX);

    let DynamicArms {
        documents: mut include_documents,
        chats: include_chats,
        projects: mut include_projects,
        initiatives: include_initiatives,
        database_rows: include_database_rows,
        databases: include_databases,
        forms: include_forms,
    } = DynamicArms::grouped(filter_ast);
    let doc_share_source = filter_ast.document_filter.as_deref().and_then(|expr| {
        strip_share_source_conjunction(expr, |lit| match lit {
            DocumentLiteral::ShareSource(source) => Some(*source),
            _ => None,
        })
    });
    let proj_share_source = filter_ast.project_filter.as_deref().and_then(|expr| {
        strip_share_source_conjunction(expr, |lit| match lit {
            ProjectLiteral::ShareSource(source) => Some(*source),
            _ => None,
        })
    });
    if matches!(
        doc_share_source.as_ref().map(|(ss, _)| *ss),
        Some(StrippedShareSource::Contradiction)
    ) {
        include_documents = false;
    }
    if matches!(
        proj_share_source.as_ref().map(|(ss, _)| *ss),
        Some(StrippedShareSource::Contradiction)
    ) {
        include_projects = false;
    }
    let document_filter = match &doc_share_source {
        Some((_, expr)) => expr.as_ref(),
        None => filter_ast.document_filter.as_deref(),
    };
    let project_filter = match &proj_share_source {
        Some((_, expr)) => expr.as_ref(),
        None => filter_ast.project_filter.as_deref(),
    };
    let (doc_source_ids, doc_exclude_source_ids) = arm_source_slots(
        doc_share_source.as_ref().map(|(ss, _)| *ss),
        source_ids,
        ss_slots,
    );
    let (proj_source_ids, proj_exclude_source_ids) = arm_source_slots(
        proj_share_source.as_ref().map(|(ss, _)| *ss),
        source_ids,
        ss_slots,
    );
    // Gated like the other three legs. Beyond skipping a union branch that can
    // never match, this keeps the NIL-id exclusion every Soup query now sends
    // from reaching `push_filter` below — see the bind-numbering note there.
    let include_calendar_events =
        !calendar_event_filter_is_impossible(filter_ast.calendar_event_filter.as_deref())
            && properties_filter_can_apply_to(
                filter_ast.properties_filter.as_deref(),
                &[PropertyEntityType::CalendarEvent],
            );

    // Full-set windows run before the position filter.
    builder.push(if property_sort {
        "TopItems AS MATERIALIZED ("
    } else {
        "TopItems AS ("
    });
    builder.push(
        "SELECT all_items.item_type, all_items.id, all_items.sort_ts, all_items.project_id, all_items.property_entity_type, ",
    );
    if name_sort {
        builder.push("all_items.sort_name, ");
    }

    builder.push(sort_key_expression(property_sort));
    builder.push(" AS sort_key FROM (");
    let mut needs_separator = false;

    if include_documents {
        push_union_separator(&mut builder, &mut needs_separator);
        let needs_task_property_joins = document_filter_needs_task_property_joins(document_filter);
        let access = DocumentArmAccess::new(document_filter, &gates);
        let fence = access.fence(Page::All, doc_source_ids, doc_exclude_source_ids);
        FencedArm::push(fence, &mut builder, |builder| {
            builder.push(grouped_document_top_clause(
                sort_method,
                needs_task_property_joins,
                name_sort,
                document_filter_is_task_only(document_filter),
            ));
            if needs_task_property_joins {
                builder.push(DOCUMENT_TASK_PROPERTY_JOINS);
            }
            builder.push(document_top_where_clause(
                sort_method,
                access,
                doc_source_ids,
                doc_exclude_source_ids,
            ));
            builder.push(build_document_filter(
                document_filter,
                Some(document_ids),
                ss_slots,
            ));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "d.id",
                access.property_probe(),
            ));
        });
    }

    if include_chats {
        push_union_separator(&mut builder, &mut needs_separator);
        let access = ReferencedEntityArm::chats(&gates, source_ids);
        FencedArm::push(access.fence(Page::All), &mut builder, |builder| {
            builder.push(grouped_chat_top_clause(sort_method, name_sort));
            builder.push(access.where_clause());
            builder.push(build_chat_filter(filter_ast.chat_filter.as_deref()));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "c.id",
                access.property_probe(),
            ));
        });
    }

    if include_projects {
        push_union_separator(&mut builder, &mut needs_separator);
        let access =
            ReferencedEntityArm::projects(&gates, proj_source_ids, proj_exclude_source_ids);
        FencedArm::push(access.fence(Page::All), &mut builder, |builder| {
            builder.push(grouped_project_top_clause(sort_method, name_sort));
            builder.push(access.where_clause());
            builder.push(build_project_filter(project_filter, ss_slots));
            builder.push(build_probed_properties_filter(
                filter_ast.properties_filter.as_deref(),
                "p.id",
                access.property_probe(),
            ));
        });
    }

    if include_calendar_events {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(grouped_calendar_event_top_clause(sort_method, name_sort));
        builder.push(build_calendar_event_filter(
            filter_ast.calendar_event_filter.as_deref(),
        ));
        builder.push(referenced_candidates(
            &gates,
            ReferenceArm::CalendarEvents,
            "event.id",
        ));
        builder.push(build_properties_filter(
            filter_ast.properties_filter.as_deref(),
            "event.id::text",
        ));
    }

    if include_initiatives {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(initiative_top_clause(
            sort_method,
            true,
            false,
            name_sort,
            filter_ast.initiative_filter.as_deref(),
        ));
        builder.push(build_initiative_filter(
            filter_ast.initiative_filter.as_deref(),
        ));
        builder.push(referenced_candidates(
            &gates,
            ReferenceArm::Initiatives,
            "i.id",
        ));
        builder.push(build_properties_filter(
            filter_ast.properties_filter.as_deref(),
            "i.id::text",
        ));
    }

    if include_database_rows {
        push_union_separator(&mut builder, &mut needs_separator);
        builder.push(database_row_top_clause(
            filter_ast.database_row_filter.as_deref(),
            sort_method,
            true,
            false,
            name_sort,
        ));
        builder.push(build_database_row_filter(
            filter_ast.database_row_filter.as_deref(),
        ));
        builder.push(referenced_candidates(
            &gates,
            ReferenceArm::DatabaseRows,
            "r.id",
        ));
        builder.push(build_properties_filter(
            filter_ast.properties_filter.as_deref(),
            "r.id::text",
        ));
    }

    if include_databases {
        push_union_separator(&mut builder, &mut needs_separator);
        let filter = filter_ast.database_filter.as_deref();
        builder.push(database_top_clause(
            sort_method,
            true,
            false,
            name_sort,
            filter,
        ));
        builder.push(build_database_filter(filter, ss_slots));
    }

    if include_forms {
        push_union_separator(&mut builder, &mut needs_separator);
        let filter = filter_ast.form_filter.as_deref();
        builder.push(form_top_clause(sort_method, true, false, name_sort, filter));
        builder.push(build_form_filter(filter, ss_slots));
    }

    // Fallback when all entity types are filtered out
    if !needs_separator {
        builder.push(
            "SELECT 'document'::text as item_type, NULL::text as id, NULL::timestamptz as sort_ts, NULL::text as project_id, NULL::property_entity_type as property_entity_type",
        );
        if name_sort {
            builder.push(", NULL::text as sort_name");
        }
        builder.push(" WHERE false");
    }

    builder.push(") all_items ");
    builder.push(property_sort_join(sort, 11));

    // Frecency exclusion join (only when exclude_frecency is true)
    if exclude_frecency {
        builder.push(
            r#"LEFT JOIN frecency_aggregates fa
                ON fa.entity_id = all_items.id
                AND fa.entity_type = all_items.item_type
                AND fa.user_id = $1
            WHERE fa.id IS NULL AND TRUE"#,
        );
    } else {
        builder.push("WHERE TRUE ");
    }

    if matches!(
        &grouping.field,
        GroupByField::Property {
            entity_type: Some(_),
            ..
        }
    ) {
        builder.push(" AND all_items.property_entity_type = $10::property_entity_type ");
    }

    // Ranking windows and the final SELECT provide their own ordering.
    builder.push("), ");

    // Rank/count the full group before applying the cursor and page cap.
    let entity_type_bind = build_grouped_items_cte(&mut builder, grouping, sort);

    // Hydrate only the rows selected for each group's page.
    let source_table = "FilteredGroupedItems";

    builder.push("Combined AS (");

    let mut combined_needs_separator = false;
    if include_documents {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_DOCUMENT_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_chats {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_CHAT_DETAIL_CLAUSE.replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_projects {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_PROJECT_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_calendar_events {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_CALENDAR_EVENT_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_initiatives {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_INITIATIVE_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_database_rows {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_DATABASE_ROW_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_databases {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_DATABASE_DETAIL_CLAUSE
                .replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if include_forms {
        push_union_separator(&mut builder, &mut combined_needs_separator);
        builder.push(
            GROUPED_FORM_DETAIL_CLAUSE.replace("GroupedItems gi", &format!("{} gi", source_table)),
        );
    }
    if !combined_needs_separator {
        builder.push(GROUPED_EMPTY_COMBINED_CLAUSE);
    }
    builder.push(") ");

    // Final SELECT with group-aware ordering
    builder.push("SELECT * FROM Combined ORDER BY ");

    match &grouping.field {
        GroupByField::Date => {
            builder.push(date_bucket_sql_order("sort_ts"));
        }
        _ => {
            if grouping.field.date_ranges().is_some() {
                builder.push("\"group_key\"::integer");
            } else {
                builder.push(group_order_expr(&grouping.field));
            }
        }
    }
    builder.push(", ");
    if property_sort || name_sort {
        builder.push(page_order(
            sort,
            &if name_sort {
                name_sort_key("\"name\"")
            } else {
                "\"sort_key\"".to_owned()
            },
            "\"sort_ts\"",
            "\"id\"",
        ));
    } else {
        builder.push("\"sort_ts\" DESC, \"id\" DESC");
    }

    // Apply LIMIT only in single-group "load more" mode. In multi-group mode the
    // result is already bounded by the per-group cap inside FilteredGroupedItems
    // (PER_GROUP_LIMIT), so a row-level LIMIT here would silently drop entire
    // groups from the response when there are many groups.
    if grouping.group_key.is_some() {
        builder.push(" LIMIT $3");
    }

    (builder, entity_type_bind)
}

/// Execute a grouped dynamic cursor soup query.
#[tracing::instrument(err, skip_all, fields(limit = i64::from(args.limit), exclude_frecency = args.exclude_frecency))]
pub async fn expanded_dynamic_cursor_soup_grouped(
    db: &PgPool,
    args: GroupedDynamicCursorArgs<'_>,
) -> Result<std::vec::IntoIter<ItemGroupingInfo>, sqlx::Error> {
    let GroupedDynamicCursorArgs {
        user_id,
        limit,
        cursor,
        exclude_frecency,
        grouping,
    } = args;

    let query_limit = limit as i64;
    let sort_method_str = cursor.sort_method().timestamp_method().to_string();
    let (cursor_id, cursor_position) = cursor.vals();
    let cursor_timestamp = cursor_position.map(|position| position.timestamp());
    let cursor_key = cursor_position.and_then(|position| position.key());
    let cursor_name = cursor_position.and_then(|position| position.name().map(ToOwned::to_owned));
    let cursor_id_str = cursor_id.as_ref().map(|u| u.to_string());
    let status_property_id = SystemPropertyKey::STATUS_UUID;
    let assignees_property_id = SystemPropertyKey::ASSIGNEES_UUID;
    // The Status category that marks a task complete; `$6` in the fixed layout.
    let completed_category = "completed";

    let mut transaction = begin_dynamic_query(db).await?;
    bound_grant_scans(&mut transaction, &DynamicArms::grouped(cursor.filter())).await?;
    let sources = fetch_user_sources(&mut transaction, user_id.as_ref()).await?;
    let gates = ArmGates::count(&mut transaction, cursor.filter(), &sources, true).await?;
    let uses_share_source = filter_uses_share_source(cursor.filter());
    let mut document_ids = DocumentIdArrays::starting_at(first_document_id_slot_for(
        cursor.filter(),
        *cursor.sort_method(),
        true,
    ));
    let (mut query_builder, entity_type_bind) = build_grouped_query(
        cursor.filter(),
        exclude_frecency,
        &grouping,
        *cursor.sort_method(),
        gates,
        &mut document_ids,
    );

    // Keep main's fixed grouping parameters; property sorts append their two
    // values and name sorts their one.
    let mut query = query_builder
        .build_query_as::<'_, GroupedSoupRow>()
        .bind(user_id.as_ref())
        .bind(sort_method_str)
        .bind(query_limit)
        .bind(cursor_timestamp)
        .bind(cursor_id_str)
        .bind(completed_category)
        .bind(status_property_id)
        .bind(assignees_property_id)
        .bind(grouping.group_key.as_ref().map(|key| {
            if let Some((_, ranges)) = grouping.field.date_ranges() {
                ranges
                    .ranges
                    .iter()
                    .position(|range| &range.key == key)
                    .map(|index| index.to_string())
                    .unwrap_or_else(|| "-1".into())
            } else {
                key.clone()
            }
        }))
        // The entity type of property grouping with an entity type filter.
        .bind(entity_type_bind);
    match *cursor.sort_method() {
        DynamicSort::Property {
            property_definition_id,
            ..
        } => {
            query = query.bind(property_definition_id).bind(cursor_key);
        }
        DynamicSort::Name { .. } => {
            query = query.bind(cursor_name);
        }
        DynamicSort::Timestamp(_) => {}
    }
    query = query.bind(&sources.all);
    if uses_share_source {
        query = query.bind(&sources.direct).bind(&sources.team_or_channel);
    }
    for ids in document_ids.into_binds() {
        query = query.bind(ids);
    }

    let query_span = PageRoute::item_tables(ItemTablesReason::Grouped)
        .fetch_decode_span(sources.all.len(), query_limit);
    let rows: Vec<GroupedSoupRow> = query
        // Unnamed statement — same rationale as expanded_dynamic_cursor_soup:
        // filter-shaped SQL text gets no reuse from the statement cache but
        // does get generic-plan flips.
        .persistent(false)
        .fetch_all(&mut *transaction)
        .instrument(query_span.clone())
        .await?;
    query_span.record("rows", i64::try_from(rows.len()).unwrap_or(i64::MAX));
    drop(query_span);
    transaction.commit().await?;

    let items = tracing::info_span!("soup.rows.convert", rows = rows.len()).in_scope(|| {
        rows.into_iter()
            .map(|row| {
                Ok(ItemGroupingInfo {
                    document_server_facts: row.item.document_server_facts(),
                    sort_key: row.group.sort_key,
                    display_order: row.group.group_order.map(|order| order as i32),
                    item: row.item.into_soup_item()?,
                    key: if let Some((_, ranges)) = grouping.field.date_ranges() {
                        row.group
                            .group_key
                            .parse::<usize>()
                            .ok()
                            .and_then(|index| ranges.ranges.get(index))
                            .map(|range| range.key.clone())
                            .unwrap_or_else(|| ranges.missing_value_bucket_key.clone())
                    } else {
                        row.group.group_key
                    },
                    total_group_count: usize::try_from(row.group.group_total_count)
                        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
                    index_in_group: usize::try_from(row.group.row_in_group)
                        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?,
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()
    })?;

    Ok(items.into_iter())
}
