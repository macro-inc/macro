//! Bounded predicates for CRM company and contact Soup lists.
//!
//! Each list is compiled only where the server's CRM listing can be matched
//! exactly from the facts a CRM record carries. Anything else stays on the
//! network path.

use std::sync::Arc;

use super::*;

/// CRM company partition of the current Soup profile.
pub fn company_partition() -> Token {
    vocabulary::token("crm_company")
}

/// CRM contact partition of the current Soup profile.
pub fn contact_partition() -> Token {
    vocabulary::token("crm_contact")
}

/// Effective visibility: a company's own `hidden`, and for a contact whether it
/// or its company is hidden.
pub fn hidden() -> Token {
    vocabulary::token("crm-hidden")
}

/// Team that owns a contact.
pub fn team_id() -> Token {
    vocabulary::token("crm-team-id")
}

/// Company a contact belongs to. Unfiled contacts have no fact.
pub fn company_id() -> Token {
    vocabulary::token("crm-company-id")
}

/// `VIEWED_UPDATED` sort key: the viewer's last view, else the record's update
/// sort key.
pub fn viewed_updated() -> Token {
    vocabulary::token("viewed-updated")
}

/// Most record IDs one local CRM list compiles. Larger ID lists stay on the
/// network path instead of failing validation.
const MAX_IDS: usize = 512;

/// The server returns at least this many companies whatever the request asks.
/// Its upper clamp, 500, is the index's own `MAX_QUERY_LIMIT`, so validation
/// already rejects a larger page.
const MIN_COMPANY_LIMIT: u16 = 20;

/// Compile a request whose only records are CRM companies or CRM contacts.
///
/// Returns `None` when the request selects no CRM records, so the caller
/// compiles it as usual.
pub fn compile(
    ast: &EntityFilterAst,
    request: SoupFlatRequest,
) -> Result<Option<LocalCompileOutcome>, CompileError> {
    let companies = companies_requested(ast);
    let contacts = contacts_requested(ast);
    if !companies && !contacts {
        return Ok(None);
    }
    let unsupported = |reason| Ok(Some(LocalCompileOutcome::Unsupported(reason)));
    if companies && contacts {
        return unsupported(UnsupportedReason::Partition("crm"));
    }
    if request.has_cursor {
        return unsupported(UnsupportedReason::Cursor);
    }
    if ast.properties_filter.is_some() || ast.favorites_only == Some(true) {
        return unsupported(UnsupportedReason::GlobalProperties);
    }
    if ast.crm_association.is_some() {
        return unsupported(UnsupportedReason::Literal("crm_association"));
    }
    let sort_attribute = match request.sort {
        SoupIndexSort::CreatedAt => vocabulary::created_at(),
        SoupIndexSort::UpdatedAt => vocabulary::updated_at(),
        SoupIndexSort::ViewedUpdated => viewed_updated(),
        SoupIndexSort::Unsupported => return unsupported(UnsupportedReason::Sort),
    };
    if let Some(reason) = other_partitions_unsupported(ast, request)? {
        return unsupported(reason);
    }

    let (partition, predicate) = if companies {
        if request.direction != SortDirection::Desc {
            return unsupported(UnsupportedReason::Sort);
        }
        if request.limit < MIN_COMPANY_LIMIT {
            return unsupported(UnsupportedReason::Literal("crm_company_limit"));
        }
        match company_predicate(ast.crm_company_filter.as_deref()) {
            Some(predicate) => (company_partition(), predicate),
            None => return unsupported(UnsupportedReason::Literal("crmCompany")),
        }
    } else {
        // The server keeps one contact per email, the one with the latest
        // interaction. Only in that order does each kept contact precede the
        // contacts it hides, so the web can drop those from the window alone
        // (`materializeReconciledSoup`).
        if request.sort != SoupIndexSort::UpdatedAt || request.direction != SortDirection::Desc {
            return unsupported(UnsupportedReason::Sort);
        }
        match ast
            .crm_contact_filter
            .as_deref()
            .and_then(contact_predicate)
        {
            Some(predicate) => (contact_partition(), predicate),
            None => return unsupported(UnsupportedReason::Literal("crmContact")),
        }
    };

    Ok(Some(LocalCompileOutcome::Supported(
        ValidatedIndexQuery::new(IndexQuery {
            profile: vocabulary::profile_v6(),
            partitions: vec![PartitionPredicate {
                partition,
                predicate,
            }],
            sort_attribute,
            sort_direction: request.direction,
            tie_break_direction: request.direction,
            limit: request.limit,
        })?,
    )))
}

/// Companies are listed unless the server skips them: an absent company filter
/// lists the team's visible companies, and the server skips only a filter it
/// reads as nil IDs alone without `hidden = true`. A filter it cannot read
/// counts as listed, so it stays on the network path.
fn companies_requested(ast: &EntityFilterAst) -> bool {
    let Some(expr) = ast.crm_company_filter.as_deref() else {
        return true;
    };
    let mut ids = Vec::new();
    let mut hidden_value = None;
    if company_terms(expr, &mut ids, &mut hidden_value).is_none() {
        return true;
    }
    hidden_value == Some(true) || ids.is_empty() || !ids.iter().all(Uuid::is_nil)
}

/// Contacts are opt-in: listed only through a filter that may match one.
fn contacts_requested(ast: &EntityFilterAst) -> bool {
    ast.crm_contact_filter.as_deref().is_some_and(|expr| {
        !proves_none(
            expr,
            |literal| matches!(literal, CrmContactLiteral::Id(id) if id.is_nil()),
        )
    })
}

/// Prove every non-CRM partition empty with the general compiler, the way a
/// call-only list does. The locally indexed partitions must be proven empty
/// here, because the general compiler would otherwise list them.
fn other_partitions_unsupported(
    ast: &EntityFilterAst,
    request: SoupFlatRequest,
) -> Result<Option<UnsupportedReason>, CompileError> {
    let proven_none = ast.document_filter.as_deref().is_some_and(|expr| {
        proves_none(
            expr,
            |literal| matches!(literal, DocumentLiteral::Id(id) if id.is_nil()),
        )
    }) && ast.project_filter.as_deref().is_some_and(|expr| {
        proves_none(expr, |literal| {
            matches!(literal, ProjectLiteral::ProjectIdSelf(id) | ProjectLiteral::ProjectId(id) if id.is_nil())
        })
    }) && ast.chat_filter.as_deref().is_some_and(|expr| {
        proves_none(
            expr,
            |literal| matches!(literal, ChatLiteral::ChatId(id) if id.is_nil()),
        )
    }) && ast.channel_filter.as_deref().is_some_and(|expr| {
        proves_none(
            expr,
            |literal| matches!(literal, ChannelLiteral::ChannelId(id) if id.is_nil()),
        )
    }) && !database_rows_requested(ast.database_row_filter.as_deref());
    if !proven_none {
        return Ok(Some(UnsupportedReason::Partition("crm")));
    }
    let mut base = ast.clone();
    base.crm_company_filter = Some(Arc::new(Expr::val(CrmCompanyLiteral::Id(Uuid::nil()))));
    base.crm_contact_filter = None;
    // The base compiler only proves emptiness; its sort is irrelevant.
    let request = SoupFlatRequest {
        sort: SoupIndexSort::CreatedAt,
        ..request
    };
    Ok(match compile_soup_flat_v4(&base, request)? {
        LocalCompileOutcome::Supported(_) => None,
        LocalCompileOutcome::Unsupported(reason) => Some(reason),
    })
}

/// A Boolean fact; `None` (never for one byte) keeps the list on the network.
fn boolean(attribute: Token, value: bool) -> Option<PredicateExpr> {
    Some(PredicateExpr::Exact {
        attribute,
        value: ExactValue::new([u8::from(value)]).ok()?,
    })
}

/// Balanced `Or` over record IDs, so a long list stays within the depth limit.
fn any_id(ids: &[Uuid]) -> PredicateExpr {
    match ids {
        [] => PredicateExpr::None,
        [id] => exact_uuid(vocabulary::id(), id),
        _ => {
            let (left, right) = ids.split_at(ids.len() / 2);
            PredicateExpr::Or(Box::new(any_id(left)), Box::new(any_id(right)))
        }
    }
}

/// The server reads a company filter as a set of IDs plus one `hidden` value:
/// IDs anywhere under `And`, or under an `Or` of IDs alone, are one ID list,
/// and a `Not` or conflicting `hidden` values make it list no companies. Pure
/// ID-only trees (`Id` or `Or` of `Id`s, without `hidden`) resolve archived
/// companies for team admins on the server, so they stay on the network path
/// just like `contact_ids_only` and `hidden = true`.
fn company_predicate(expr: Option<&Expr<CrmCompanyLiteral>>) -> Option<PredicateExpr> {
    if expr.is_some_and(company_ids_only) {
        return None;
    }
    let mut ids = Vec::new();
    let mut hidden_value = None;
    if let Some(expr) = expr {
        company_terms(expr, &mut ids, &mut hidden_value)?;
    }
    if ids.len() > MAX_IDS || hidden_value == Some(true) {
        return None;
    }
    let visibility = boolean(hidden(), hidden_value.unwrap_or(false))?;
    if ids.is_empty() {
        return Some(visibility);
    }
    if ids.iter().all(Uuid::is_nil) {
        return None;
    }
    Some(PredicateExpr::And(
        Box::new(any_id(&ids)),
        Box::new(visibility),
    ))
}

fn company_ids_only(expr: &Expr<CrmCompanyLiteral>) -> bool {
    match expr {
        Expr::Literal(CrmCompanyLiteral::Id(_)) => true,
        Expr::Or(left, right) => company_ids_only(left) && company_ids_only(right),
        _ => false,
    }
}

fn company_terms(
    expr: &Expr<CrmCompanyLiteral>,
    ids: &mut Vec<Uuid>,
    hidden_value: &mut Option<bool>,
) -> Option<()> {
    match expr {
        Expr::Literal(CrmCompanyLiteral::Id(id)) => ids.push(*id),
        Expr::Literal(CrmCompanyLiteral::Hidden(value)) => {
            if hidden_value.is_some_and(|current| current != *value) {
                return None;
            }
            *hidden_value = Some(*value);
        }
        Expr::Literal(CrmCompanyLiteral::Search(_)) => return None,
        Expr::And(left, right) => {
            company_terms(left, ids, hidden_value)?;
            company_terms(right, ids, hidden_value)?;
        }
        Expr::Or(_, _) => company_ids(expr, ids)?,
        Expr::Not(_) => return None,
    }
    Some(())
}

fn company_ids(expr: &Expr<CrmCompanyLiteral>, ids: &mut Vec<Uuid>) -> Option<()> {
    match expr {
        Expr::Literal(CrmCompanyLiteral::Id(id)) => ids.push(*id),
        Expr::Or(left, right) => {
            company_ids(left, ids)?;
            company_ids(right, ids)?;
        }
        _ => return None,
    }
    Some(())
}

/// The server lists visible contacts, one per lower-cased email address,
/// unless the filter is IDs alone or names a visibility. Compile only the
/// visible-contact shapes: no ID-only trees, no `hidden` except `false` on an
/// `And` path from the root (which keeps the visible-only rule), and no email
/// or text search, whose matching the index does not reproduce.
fn contact_predicate(expr: &Expr<CrmContactLiteral>) -> Option<PredicateExpr> {
    if contact_ids_only(expr)
        || !contact_hidden_conjunctive(expr, true)
        || contact_id_count(expr) > MAX_IDS
    {
        return None;
    }
    let predicate = contact_expr(expr)?;
    if contact_names_hidden(expr) {
        return Some(predicate);
    }
    Some(PredicateExpr::And(
        Box::new(predicate),
        Box::new(boolean(hidden(), false)?),
    ))
}

fn contact_ids_only(expr: &Expr<CrmContactLiteral>) -> bool {
    match expr {
        Expr::Literal(CrmContactLiteral::Id(_)) => true,
        Expr::Or(left, right) => contact_ids_only(left) && contact_ids_only(right),
        _ => false,
    }
}

fn contact_hidden_conjunctive(expr: &Expr<CrmContactLiteral>, conjunctive: bool) -> bool {
    match expr {
        Expr::Literal(CrmContactLiteral::Hidden(value)) => conjunctive && !value,
        Expr::Literal(_) => true,
        Expr::And(left, right) => {
            contact_hidden_conjunctive(left, conjunctive)
                && contact_hidden_conjunctive(right, conjunctive)
        }
        Expr::Or(left, right) => {
            contact_hidden_conjunctive(left, false) && contact_hidden_conjunctive(right, false)
        }
        Expr::Not(inner) => contact_hidden_conjunctive(inner, false),
    }
}

fn contact_names_hidden(expr: &Expr<CrmContactLiteral>) -> bool {
    match expr {
        Expr::Literal(literal) => matches!(literal, CrmContactLiteral::Hidden(_)),
        Expr::And(left, right) | Expr::Or(left, right) => {
            contact_names_hidden(left) || contact_names_hidden(right)
        }
        Expr::Not(inner) => contact_names_hidden(inner),
    }
}

fn contact_id_count(expr: &Expr<CrmContactLiteral>) -> usize {
    match expr {
        Expr::Literal(CrmContactLiteral::Id(_)) => 1,
        Expr::Literal(_) => 0,
        Expr::And(left, right) | Expr::Or(left, right) => {
            contact_id_count(left) + contact_id_count(right)
        }
        Expr::Not(inner) => contact_id_count(inner),
    }
}

fn contact_expr(expr: &Expr<CrmContactLiteral>) -> Option<PredicateExpr> {
    Some(match expr {
        Expr::Literal(literal) => match literal {
            CrmContactLiteral::Include => PredicateExpr::All,
            CrmContactLiteral::Id(id) => exact_uuid(vocabulary::id(), id),
            CrmContactLiteral::CompanyId(id) => exact_uuid(company_id(), id),
            CrmContactLiteral::TeamId(id) => exact_uuid(team_id(), id),
            CrmContactLiteral::Hidden(value) => boolean(hidden(), *value)?,
            CrmContactLiteral::Email(_) | CrmContactLiteral::Search(_) => return None,
        },
        Expr::And(left, right) => PredicateExpr::And(
            Box::new(contact_expr(left)?),
            Box::new(contact_expr(right)?),
        ),
        Expr::Or(left, right) => PredicateExpr::Or(
            Box::new(contact_expr(left)?),
            Box::new(contact_expr(right)?),
        ),
        Expr::Not(inner) => PredicateExpr::Not(Box::new(contact_expr(inner)?)),
    })
}
