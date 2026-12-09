//! Database row clauses for the flat and grouped Soup queries: a row is visible
//! when its database is untrashed and the viewer holds a grant on it, edits a
//! live form over it, views a live form over it that shares its responses, or
//! holds a grant on the live artifact whose own database it is.

use filter_ast::Expr;
use item_filters::ast::database_row::DatabaseRowLiteral;
use pagination_types::SimpleSortMethod;

use super::access_semi_join;

pub(in crate::pg_soup_repo) use item_filters::ast::database_row::database_rows_requested as database_row_opted_in;

pub(in crate::pg_soup_repo) fn build_database_row_filter(
    filter: Option<&Expr<DatabaseRowLiteral>>,
) -> String {
    fn fold(expr: &Expr<DatabaseRowLiteral>) -> String {
        match expr {
            Expr::And(a, b) => format!("({} AND {})", fold(a), fold(b)),
            Expr::Or(a, b) => format!("({} OR {})", fold(a), fold(b)),
            Expr::Not(a) => format!("NOT ({})", fold(a)),
            Expr::Literal(DatabaseRowLiteral::Include) => "TRUE".to_owned(),
            Expr::Literal(DatabaseRowLiteral::TableId(id)) => format!("r.table_id = '{id}'"),
            Expr::Literal(DatabaseRowLiteral::Id(id)) => format!("r.id = '{id}'"),
        }
    }
    filter
        .map(|expr| format!(" AND ({})", fold(expr)))
        .unwrap_or_default()
}

/// Databases the viewer reaches through a live form over them: as its editor,
/// or as its viewer when it shares its responses.
const FORM_SEMI_JOIN: &str = r#"row_database.database_id IN (
                    SELECT f.database_id
                    FROM forms f
                    JOIN entity_access ea ON ea.entity_id = f.id AND ea.entity_type = 'form'
                    JOIN user_source_ids us ON us.source_id = ea.source_id
                    WHERE f.trashed_at IS NULL
                    AND (
                        ea.access_level IN ('edit', 'owner')
                        OR (ea.access_level = 'view' AND f.responses_visible)
                    )
                )"#;

/// Databases the viewer reaches through a grant on the live artifact they
/// belong to; the artifact's link share grants nothing here. As a set, like
/// the arms above: every artifact the viewer can open, read through all their
/// document grants, which a page over every table needs so the planner can
/// hash the arms instead of probing per database.
const ARTIFACT_SEMI_JOIN: &str = r#"row_database.database_id IN (
                    SELECT a.database_id
                    FROM artifacts a
                    JOIN "Document" doc ON doc.id = a.document_id
                    JOIN entity_access ea ON ea.entity_id::text = a.document_id AND ea.entity_type = 'document'
                    JOIN user_source_ids us ON us.source_id = ea.source_id
                    WHERE a.database_id IS NOT NULL
                    AND doc."deletedAt" IS NULL
                )"#;

/// The same arm, correlated: checks the one artifact of each database read.
/// Only for a page the filter pins to named tables or rows, where building
/// the whole set above costs more than the page.
const ARTIFACT_EXISTS: &str = r#"EXISTS (
                    SELECT 1
                    FROM artifacts a
                    JOIN "Document" doc ON doc.id = a.document_id
                    JOIN entity_access ea ON ea.entity_id::text = a.document_id AND ea.entity_type = 'document'
                    JOIN user_source_ids us ON us.source_id = ea.source_id
                    WHERE a.database_id = row_database.database_id
                    AND doc."deletedAt" IS NULL
                )"#;

/// Whether the filter bounds correlated artifact probes to named rows or a
/// single table. A disjunction of table filters can repeat the same grant
/// lookup for every row in those tables, so it uses the shared grant set.
fn pins_rows(filter: &Expr<DatabaseRowLiteral>, allow_table_pin: bool) -> bool {
    match filter {
        Expr::Literal(DatabaseRowLiteral::Id(_)) => true,
        Expr::Literal(DatabaseRowLiteral::TableId(_)) => allow_table_pin,
        Expr::And(left, right) => {
            pins_rows(left, allow_table_pin) || pins_rows(right, allow_table_pin)
        }
        Expr::Or(left, right) => pins_rows(left, false) && pins_rows(right, false),
        Expr::Not(_) | Expr::Literal(DatabaseRowLiteral::Include) => false,
    }
}

/// Rows are never viewed on their own: `ViewedAt` sorts them last and `ViewedUpdated`
/// uses `updated_at`, matching [`soup_types::item::SoupItem`]'s cursor.
pub(super) fn database_row_top_clause(
    filter: Option<&Expr<DatabaseRowLiteral>>,
    sort: SimpleSortMethod,
    grouped: bool,
    property_sort: bool,
    name_sort: bool,
) -> String {
    let sort_ts = match sort {
        SimpleSortMethod::CreatedAt => "r.created_at",
        SimpleSortMethod::ViewedAt => "'1970-01-01 00:00:00+00'",
        SimpleSortMethod::UpdatedAt | SimpleSortMethod::ViewedUpdated => "r.updated_at",
    };
    let group_columns = if grouped {
        ", NULL::text as project_id, 'DATABASE_ROW'::property_entity_type as property_entity_type"
    } else if property_sort {
        ", 'DATABASE_ROW'::property_entity_type as property_entity_type"
    } else {
        ""
    };
    // Rows sort in the unnamed tail, so a name-sorted page always puts them last.
    let name_column = super::name_sort_column(name_sort, "NULL::text");
    format!(
        r#"SELECT 'database_row'::text as item_type, r.id::text as id,
        {sort_ts}::timestamptz as sort_ts {group_columns}{name_column}
        FROM database_rows r
        JOIN database_tables row_table ON row_table.id = r.table_id
        JOIN database_entities row_database ON row_database.database_id = row_table.database_id
        WHERE row_database.trashed_at IS NULL AND ({} OR {} OR {})"#,
        access_semi_join("row_database.database_id::text", "database"),
        FORM_SEMI_JOIN,
        if filter.is_some_and(|filter| pins_rows(filter, true)) {
            ARTIFACT_EXISTS
        } else {
            ARTIFACT_SEMI_JOIN
        },
    )
}
