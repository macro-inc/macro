//! Macro form clauses for the flat and grouped Soup queries. A form is
//! visible when the viewer holds a grant on it, as the forms catalog lists
//! them: a public form the viewer holds no grant on is not listed. Trashed
//! forms, and forms kept out of Drive, stay out unless the filter names
//! that state.

use filter_ast::{Expr, ExprFrame};
use item_filters::ast::form::{FormLiteral, form_filter_names_hidden, form_filter_names_trash};
use models_pagination::SimpleSortMethod;
use recursion::CollapsibleExt;

use super::{
    ShareSourceSlots, name_sort_column, nullable_eq, push_not_inward, sql_string_literal,
    uuid_share_source_sql,
};

pub(in crate::outbound::pg_soup_repo) use item_filters::ast::form::forms_requested as form_opted_in;

/// The name a form goes by, `fde.name` from [`FORM_NAME_JOIN`] or its own.
const FORM_NAME: &str = "COALESCE(fde.name, fm.name)";

/// A form that created its database (`name_follows_database`) goes by that
/// database's name. A fenced lateral reads it once per such form: the sort
/// column is repeated in the page's keyset and window, and an inline
/// subquery would run again for each mention; joined plainly, every form
/// would probe the database.
const FORM_NAME_JOIN: &str = " LEFT JOIN LATERAL (
            SELECT fde.name FROM database_entities fde
            WHERE fm.name_follows_database AND fde.database_id = fm.database_id
            OFFSET 0
        ) fde ON true";

/// The viewer holds a grant on the form aliased `fm`.
const FORM_ACCESS: &str = r#"fm.id IN (
                    SELECT ea.entity_id
                    FROM entity_access ea
                    WHERE ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        AND ea.entity_type = 'form'
                )"#;

/// [`FORM_ACCESS`] checked per form, for a filter that names its
/// candidates by id or folder: Postgres reads those few rows by index, and
/// the fence stops it hashing the viewer's whole grant set for them.
const FORM_ACCESS_PER_CANDIDATE: &str = r#"EXISTS (
                    SELECT 1 FROM entity_access ea
                    WHERE ea.entity_id = fm.id
                        AND ea.entity_type = 'form'
                        AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                    OFFSET 0
                )"#;

/// Whether every form the filter admits is one it names by id or a folder
/// it names holds.
pub(super) fn form_candidates_named(filter: Option<&Expr<FormLiteral>>) -> bool {
    filter.is_some_and(|expr| {
        expr.collapse_frames(|frame: ExprFrame<bool, _>| match frame {
            ExprFrame::And(a, b) => a || b,
            ExprFrame::Or(a, b) => a && b,
            ExprFrame::Not(_) => false,
            ExprFrame::Literal(literal) => {
                matches!(literal, FormLiteral::Id(_) | FormLiteral::ProjectId(_))
            }
        })
    })
}

/// The filter's predicate on `fm`, appended to the arm's `WHERE`.
pub(in crate::outbound::pg_soup_repo) fn build_form_filter(
    filter: Option<&Expr<FormLiteral>>,
    share_source_slots: Option<ShareSourceSlots>,
) -> String {
    let Some(expr) = filter else {
        return String::new();
    };
    let predicate = push_not_inward(expr, false).collapse_frames(|frame| match frame {
        ExprFrame::And(a, b) => format!("({a} AND {b})"),
        ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        ExprFrame::Not(a) => format!("(NOT {a})"),
        ExprFrame::Literal(literal) => form_literal_sql(&literal, share_source_slots),
    });
    format!(" AND {predicate}")
}

fn form_literal_sql(literal: &FormLiteral, share_source_slots: Option<ShareSourceSlots>) -> String {
    match literal {
        FormLiteral::Include => "TRUE".to_owned(),
        FormLiteral::Id(id) => format!("fm.id = '{id}'"),
        FormLiteral::Owner(owner) => {
            format!(
                "fm.owner_id = {}",
                sql_string_literal(&owner.principal_id())
            )
        }
        FormLiteral::ProjectId(id) => nullable_eq("fm.project_id", id),
        FormLiteral::Trashed(true) => "fm.trashed_at IS NOT NULL".to_owned(),
        FormLiteral::Trashed(false) => "fm.trashed_at IS NULL".to_owned(),
        FormLiteral::HiddenInDrive(hidden) => {
            format!("fm.is_hidden_in_drive = {hidden}")
        }
        FormLiteral::ShareSource(source) => {
            uuid_share_source_sql("fm.id", "form", *source, share_source_slots)
        }
    }
}

/// The forms arm of `TopItems`, gated on access and on the trash and Drive
/// visibility the filter leaves to the default. Forms have no view history:
/// `ViewedAt` sorts them last and `ViewedUpdated` uses `updated_at`,
/// matching [`models_soup::item::SoupItem`]'s cursor.
pub(super) fn form_top_clause(
    sort: SimpleSortMethod,
    grouped: bool,
    property_sort: bool,
    name_sort: bool,
    filter: Option<&Expr<FormLiteral>>,
) -> String {
    let sort_ts = match sort {
        SimpleSortMethod::CreatedAt => "fm.created_at",
        SimpleSortMethod::ViewedAt => "'1970-01-01 00:00:00+00'",
        SimpleSortMethod::UpdatedAt | SimpleSortMethod::ViewedUpdated => "fm.updated_at",
    };
    // Forms carry no properties.
    let group_columns = if grouped {
        ", fm.project_id as project_id, NULL::property_entity_type as property_entity_type"
    } else if property_sort {
        ", NULL::property_entity_type as property_entity_type"
    } else {
        ""
    };
    let name_column = name_sort_column(name_sort, FORM_NAME);
    let name_join = if name_sort { FORM_NAME_JOIN } else { "" };
    let trash_gate = if form_filter_names_trash(filter) {
        ""
    } else {
        "fm.trashed_at IS NULL AND "
    };
    let hidden_gate = if form_filter_names_hidden(filter) {
        ""
    } else {
        "NOT fm.is_hidden_in_drive AND "
    };
    let access = if form_candidates_named(filter) {
        FORM_ACCESS_PER_CANDIDATE
    } else {
        FORM_ACCESS
    };
    format!(
        r#"SELECT 'form'::text as item_type, fm.id::text as id,
        {sort_ts}::timestamptz as sort_ts {group_columns}{name_column}
        FROM forms fm{name_join}
        WHERE {trash_gate}{hidden_gate}{access}"#
    )
}
