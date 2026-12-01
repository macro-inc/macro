//! Macro form clauses for the flat and grouped Soup queries. A form is
//! visible when the viewer holds a grant on it, as the forms catalog lists
//! them: a public form the viewer holds no grant on is not listed. Trashed
//! forms, and forms kept out of Drive, stay out unless the filter names
//! that state.

use filter_ast::{Expr, ExprFrame};
use item_filters::ast::form::{FormLiteral, form_filter_names_hidden, form_filter_names_trash};
use models_pagination::SimpleSortMethod;
use recursion::CollapsibleExt;

use super::{name_sort_column, nullable_eq, push_not_inward, sql_string_literal};

pub(in crate::outbound::pg_soup_repo) use item_filters::ast::form::forms_requested as form_opted_in;

/// The viewer holds a grant on the form aliased `fm`.
const FORM_ACCESS: &str = r#"fm.id IN (
                    SELECT ea.entity_id
                    FROM entity_access ea
                    WHERE ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
                        AND ea.entity_type = 'form'
                )"#;

/// The filter's predicate on `fm`, appended to the arm's `WHERE`.
pub(in crate::outbound::pg_soup_repo) fn build_form_filter(
    filter: Option<&Expr<FormLiteral>>,
) -> String {
    let Some(expr) = filter else {
        return String::new();
    };
    let predicate = push_not_inward(expr, false).collapse_frames(|frame| match frame {
        ExprFrame::And(a, b) => format!("({a} AND {b})"),
        ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        ExprFrame::Not(a) => format!("(NOT {a})"),
        ExprFrame::Literal(literal) => form_literal_sql(&literal),
    });
    format!(" AND {predicate}")
}

fn form_literal_sql(literal: &FormLiteral) -> String {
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
    let name_column = name_sort_column(name_sort, "fm.name");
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
    format!(
        r#"SELECT 'form'::text as item_type, fm.id::text as id,
        {sort_ts}::timestamptz as sort_ts {group_columns}{name_column}
        FROM forms fm
        WHERE {trash_gate}{hidden_gate}{FORM_ACCESS}"#
    )
}
