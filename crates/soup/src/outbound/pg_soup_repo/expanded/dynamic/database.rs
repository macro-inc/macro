//! Macro database clauses for the flat and grouped Soup queries. A database
//! is visible when the viewer holds a grant on it, edits a live form over
//! it, or views a live form over it that shares its responses: the access
//! the databases catalog lists. Trashed databases, and those behind a form
//! kept out of Drive, stay out unless the filter names that state.

use filter_ast::{Expr, ExprFrame};
use item_filters::ast::database::{
    DatabaseLiteral, database_filter_names_hidden, database_filter_names_trash,
};
use models_pagination::SimpleSortMethod;
use recursion::CollapsibleExt;

use super::{
    ShareSourceSlots, name_sort_column, nullable_eq, push_not_inward, sql_string_literal,
    uuid_share_source_sql,
};

pub(in crate::outbound::pg_soup_repo) use item_filters::ast::database::databases_requested as database_opted_in;

/// Whether a form kept out of Drive, such as a channel poll, writes to the
/// database aliased `de`.
const DATABASE_HIDDEN_IN_DRIVE: &str = r#"EXISTS (
                    SELECT 1 FROM forms hidden_form
                    WHERE hidden_form.database_id = de.database_id
                        AND hidden_form.is_hidden_in_drive
                )"#;

/// The viewer reaches the database aliased `de` through a grant on it, or
/// through a live form over it: as its editor, or as its viewer when the
/// form shares its responses. Mirrors the databases catalog. One semi-join
/// over both grant sets, not an `OR` of two: Postgres answers an `OR` of
/// `IN`s by filtering a scan of every database.
const DATABASE_ACCESS: &str = r#"de.database_id IN (
                    SELECT ea.entity_id
                    FROM entity_access ea
                    WHERE ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        AND ea.entity_type = 'database'
                    UNION
                    SELECT access_form.database_id
                    FROM entity_access ea
                    JOIN forms access_form ON access_form.id = ea.entity_id
                    WHERE ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        AND ea.entity_type = 'form'
                        AND access_form.trashed_at IS NULL
                        AND (
                            ea.access_level IN ('edit', 'owner')
                            OR (ea.access_level = 'view' AND access_form.responses_visible)
                        )
                )"#;

/// [`DATABASE_ACCESS`] checked per database, for a filter that names its
/// candidates by id or folder: Postgres reads those few rows by index, and
/// the fences stop it hashing the viewer's whole grant set for them.
const DATABASE_ACCESS_PER_CANDIDATE: &str = r#"(
                    EXISTS (
                        SELECT 1 FROM entity_access ea
                        WHERE ea.entity_id = de.database_id
                            AND ea.entity_type = 'database'
                            AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        OFFSET 0
                    )
                    OR EXISTS (
                        SELECT 1 FROM forms access_form
                        JOIN entity_access ea
                            ON ea.entity_id = access_form.id AND ea.entity_type = 'form'
                        WHERE access_form.database_id = de.database_id
                            AND access_form.trashed_at IS NULL
                            AND (
                                ea.access_level IN ('edit', 'owner')
                                OR (ea.access_level = 'view' AND access_form.responses_visible)
                            )
                            AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        OFFSET 0
                    )
                )"#;

/// Whether every database the filter admits is one it names by id or a
/// folder it names holds.
pub(super) fn database_candidates_named(filter: Option<&Expr<DatabaseLiteral>>) -> bool {
    filter.is_some_and(|expr| {
        expr.collapse_frames(|frame: ExprFrame<bool, _>| match frame {
            ExprFrame::And(a, b) => a || b,
            ExprFrame::Or(a, b) => a && b,
            ExprFrame::Not(_) => false,
            ExprFrame::Literal(literal) => matches!(
                literal,
                DatabaseLiteral::Id(_) | DatabaseLiteral::ProjectId(_)
            ),
        })
    })
}

/// The filter's predicate on `de`, appended to the arm's `WHERE`.
pub(in crate::outbound::pg_soup_repo) fn build_database_filter(
    filter: Option<&Expr<DatabaseLiteral>>,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    let Some(expr) = filter else {
        return String::new();
    };
    let predicate = push_not_inward(expr, false).collapse_frames(|frame| match frame {
        ExprFrame::And(a, b) => format!("({a} AND {b})"),
        ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        ExprFrame::Not(a) => format!("(NOT {a})"),
        ExprFrame::Literal(literal) => database_literal_sql(&literal, share_source_slots),
    });
    format!(" AND {predicate}")
}

fn database_literal_sql(
    literal: &DatabaseLiteral,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    match literal {
        DatabaseLiteral::Include => "TRUE".to_owned(),
        DatabaseLiteral::Id(id) => format!("de.database_id = '{id}'"),
        DatabaseLiteral::Owner(owner) => {
            format!("de.user_id = {}", sql_string_literal(&owner.principal_id()))
        }
        DatabaseLiteral::ProjectId(id) => nullable_eq("de.project_id", id),
        DatabaseLiteral::Trashed(true) => "de.trashed_at IS NOT NULL".to_owned(),
        DatabaseLiteral::Trashed(false) => "de.trashed_at IS NULL".to_owned(),
        DatabaseLiteral::HiddenInDrive(true) => DATABASE_HIDDEN_IN_DRIVE.to_owned(),
        DatabaseLiteral::HiddenInDrive(false) => format!("NOT {DATABASE_HIDDEN_IN_DRIVE}"),
        DatabaseLiteral::ShareSource(source) => {
            uuid_share_source_sql("de.database_id", "database", *source, share_source_slots)
        }
    }
}

/// The databases arm of `TopItems`, gated on access and on the trash and
/// Drive visibility the filter leaves to the default. Databases have no
/// view history: `ViewedAt` sorts them last and `ViewedUpdated` uses
/// `updated_at`, matching [`models_soup::item::SoupItem`]'s cursor.
pub(super) fn database_top_clause(
    sort: SimpleSortMethod,
    grouped: bool,
    property_sort: bool,
    name_sort: bool,
    filter: Option<&Expr<DatabaseLiteral>>,
) -> String {
    let sort_ts = match sort {
        SimpleSortMethod::CreatedAt => "de.created_at",
        SimpleSortMethod::ViewedAt => "'1970-01-01 00:00:00+00'",
        SimpleSortMethod::UpdatedAt | SimpleSortMethod::ViewedUpdated => "de.updated_at",
    };
    // Databases carry no properties.
    let group_columns = if grouped {
        ", de.project_id as project_id, NULL::property_entity_type as property_entity_type"
    } else if property_sort {
        ", NULL::property_entity_type as property_entity_type"
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, "de.name");
    let trash_gate = if database_filter_names_trash(filter) {
        ""
    } else {
        "de.trashed_at IS NULL AND "
    };
    let hidden_gate = if database_filter_names_hidden(filter) {
        String::new()
    } else {
        format!("NOT {DATABASE_HIDDEN_IN_DRIVE} AND ")
    };
    let access = if database_candidates_named(filter) {
        DATABASE_ACCESS_PER_CANDIDATE
    } else {
        DATABASE_ACCESS
    };
    format!(
        r#"SELECT 'database'::text as item_type, de.database_id::text as id,
        {sort_ts}::timestamptz as sort_ts {group_columns}{name_column}
        FROM database_entities de
        WHERE {trash_gate}{hidden_gate}{access}"#
    )
}
