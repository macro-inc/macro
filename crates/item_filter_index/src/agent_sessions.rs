//! The agent-session partition of the current Soup profile.
//!
//! Mirrors the server's broad session list (`soup` crate,
//! `pg_soup_repo/agent_session.rs`) from the record's own facts, as every
//! other Soup list does: sessions are opt-in, a filter that names only the nil
//! id leaves them out, and a hidden session is listed only for the people who
//! follow it.
//!
//! Access is implied by a record's arrival in the cache, and only lists scoped
//! to an owner compile. The Agents list is scoped to the viewer, so its owner
//! filter already leaves out every other owner's session, hidden or not, and
//! for the viewer's own sessions "the owner follows it" is "the viewer follows
//! it". Lists that name sessions by id stay on the server, which returns a
//! named session even when it is hidden. Every owner-scoped session list the
//! app reads is the viewer's own; one scoped to another owner would also list,
//! from a cache that holds them, hidden sessions that owner follows.

use std::sync::Arc;

use item_filters::ast::agent_session::{AgentSessionSource, AgentSessionVisibility};

use super::*;

/// Agent-session partition of the current Soup profile.
pub fn partition() -> Token {
    vocabulary::token("agent_session")
}

/// Who started the session, as its GraphQL enum names it (`USER`).
pub fn source() -> Token {
    vocabulary::token("agent-session-source")
}

/// Where the session is shown, as its GraphQL enum names it (`LISTED`).
pub fn visibility() -> Token {
    vocabulary::token("agent-session-visibility")
}

/// Whether the session's owner follows it (has prompted it from the session
/// itself), which lists a hidden session for them.
pub fn owner_follows() -> Token {
    vocabulary::token("agent-session-owner-follows")
}

/// The GraphQL enum value of a session source, which projections index.
pub fn source_value(source: AgentSessionSource) -> &'static str {
    match source {
        AgentSessionSource::User => "USER",
        AgentSessionSource::Agent => "AGENT",
        AgentSessionSource::Routine => "ROUTINE",
    }
}

/// The GraphQL enum value of a session visibility, which projections index.
pub fn visibility_value(visibility: AgentSessionVisibility) -> &'static str {
    match visibility {
        AgentSessionVisibility::Listed => "LISTED",
        AgentSessionVisibility::Unlisted => "UNLISTED",
        AgentSessionVisibility::Hidden => "HIDDEN",
    }
}

/// Whether the filter has a session leg the older profiles refuse: one that
/// does not prove itself empty with a positive nil id, as confined views do.
pub(crate) fn present(ast: &EntityFilterAst) -> bool {
    ast.agent_session_filter.as_deref().is_some_and(|expr| {
        !proves_none(
            expr,
            |literal| matches!(literal, AgentSessionLiteral::Id(id) if id.is_nil()),
        )
    })
}

/// Compile a request with a session leg: the other partitions as the current
/// profile compiles them, plus this one. A leg the server answers with no
/// sessions (no opt-in, or only the nil id) compiles to an empty partition.
///
/// Favorites and property filters stay on the server, which adds favorite
/// sessions itself and drops the session leg for most property filters. The
/// server's session leg always sorts descending. A leg that can list sessions
/// compiles only when it requires an owner and names no session by id (see
/// the module docs).
pub(crate) fn compile(
    ast: &EntityFilterAst,
    request: SoupFlatRequest,
) -> Result<LocalCompileOutcome, CompileError> {
    let unsupported = Ok(LocalCompileOutcome::Unsupported(
        UnsupportedReason::Partition("agent_session"),
    ));
    let Some(filter) = ast.agent_session_filter.as_deref() else {
        return unsupported;
    };
    if request.direction != SortDirection::Desc
        || ast.properties_filter.is_some()
        || ast.favorites_only == Some(true)
    {
        return unsupported;
    }

    // Let the existing compiler decide every other partition, with sessions
    // left out the way confined views leave them out.
    let mut base = ast.clone();
    base.agent_session_filter = Some(Arc::new(Expr::val(AgentSessionLiteral::Id(Uuid::nil()))));
    let base = match compile_soup_flat_v4(&base, request)? {
        LocalCompileOutcome::Supported(query) => query,
        unsupported => return Ok(unsupported),
    };

    let predicate = if !opted_in(filter) || names_only_the_nil_id(filter) {
        PredicateExpr::None
    } else if requires_owner(filter) && !names_an_id(filter, false) {
        listed_predicate(filter)?
    } else {
        return unsupported;
    };

    let mut query = base.as_query().clone();
    query.profile = vocabulary::profile_v6();
    query.partitions.push(PartitionPredicate {
        partition: partition(),
        predicate,
    });
    Ok(LocalCompileOutcome::Supported(ValidatedIndexQuery::new(
        query,
    )?))
}

/// The filter's literals, over sessions that are not hidden or that their
/// owner follows. The required owner literal makes the owner's follow the
/// one that counts.
fn listed_predicate(filter: &Expr<AgentSessionLiteral>) -> Result<PredicateExpr, CompileError> {
    let listed = PredicateExpr::Or(
        Box::new(PredicateExpr::Not(Box::new(exact_utf8(
            visibility(),
            visibility_value(AgentSessionVisibility::Hidden),
        )?))),
        Box::new(PredicateExpr::Exact {
            attribute: owner_follows(),
            value: ExactValue::new([1])?,
        }),
    );
    Ok(PredicateExpr::And(
        Box::new(compile_expr(Some(filter), compile_literal)?),
        Box::new(listed),
    ))
}

fn compile_literal(literal: &AgentSessionLiteral) -> Result<PredicateExpr, CompileError> {
    Ok(match literal {
        // Include only opts the query in; it constrains nothing.
        AgentSessionLiteral::Include => PredicateExpr::All,
        AgentSessionLiteral::Id(id) => exact_uuid(vocabulary::id(), id),
        AgentSessionLiteral::Owner(owner) => {
            return exact_utf8(vocabulary::owner(), owner.principal_id());
        }
        AgentSessionLiteral::Source(value) => return exact_utf8(source(), source_value(*value)),
        AgentSessionLiteral::Visibility(value) => {
            return exact_utf8(visibility(), visibility_value(*value));
        }
    })
}

/// The server's `opted_in`: an `Include`, or naming ids or owners, outside a
/// `Not`. Source and visibility only narrow.
fn opted_in(expr: &Expr<AgentSessionLiteral>) -> bool {
    match expr {
        Expr::Literal(literal) => matches!(
            literal,
            AgentSessionLiteral::Include
                | AgentSessionLiteral::Id(_)
                | AgentSessionLiteral::Owner(_)
        ),
        Expr::And(left, right) | Expr::Or(left, right) => opted_in(left) || opted_in(right),
        Expr::Not(_) => false,
    }
}

/// The server's `names_only_the_nil_id`: the filter can match only the nil id.
fn names_only_the_nil_id(expr: &Expr<AgentSessionLiteral>) -> bool {
    match expr {
        Expr::Literal(AgentSessionLiteral::Id(id)) => id.is_nil(),
        Expr::Literal(_) | Expr::Not(_) => false,
        Expr::And(left, right) => names_only_the_nil_id(left) || names_only_the_nil_id(right),
        Expr::Or(left, right) => names_only_the_nil_id(left) && names_only_the_nil_id(right),
    }
}

/// Whether every session the filter matches has an owner it names: an
/// `Owner` literal reached through `And` alone.
fn requires_owner(expr: &Expr<AgentSessionLiteral>) -> bool {
    match expr {
        Expr::Literal(literal) => matches!(literal, AgentSessionLiteral::Owner(_)),
        Expr::And(left, right) => requires_owner(left) || requires_owner(right),
        Expr::Or(left, right) => requires_owner(left) && requires_owner(right),
        Expr::Not(_) => false,
    }
}

/// Whether the filter names a session id outside a `Not` (the server's
/// `explicitly_named_ids`), which lists that session even when it is hidden.
fn names_an_id(expr: &Expr<AgentSessionLiteral>, negated: bool) -> bool {
    match expr {
        Expr::Literal(AgentSessionLiteral::Id(_)) => !negated,
        Expr::Literal(_) => false,
        Expr::Not(inner) => names_an_id(inner, true),
        Expr::And(left, right) | Expr::Or(left, right) => {
            names_an_id(left, negated) || names_an_id(right, negated)
        }
    }
}
