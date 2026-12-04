//! The notified-at candidate query: one keyset-paginated page of entities the
//! user holds a live notification for, newest notification first.
//!
//! Every candidate is gated on existence, deletion and access, and on the
//! request's filters where soup owns the fold (documents, chats, projects,
//! calendar events, properties). Channel, channel-thread, email,
//! foreign-entity candidates are gated on access (plus the
//! notification-state and, for emails, importance conjuncts their trees
//! imply): their filter trees fold in their own domains' query
//! builders, so the service applies them in full when it hydrates the page
//! through those legs and drops the candidates that fail, refilling from the
//! next candidate page. A short page from this query therefore still means
//! the feed is exhausted, but a short hydrated page does not.
//!
//! A channel notification that names a message as its secondary event item
//! (mentions and thread replies) is keyed as a `channel_message` candidate on
//! that message — the thread root — because that is the row the client
//! attributes the notification to; the channel row keeps only channel-level
//! notifications.

use filter_ast::Expr;
use item_filters::ast::EntityFilterAst;
use item_filters::ast::agent_session::AgentSessionLiteral;
use item_filters::ast::calendar_event::CalendarEventLiteral;
use item_filters::ast::foreign_entity::ForeignEntityLiteral;
use item_filters::ast::properties::{PropertyEntityType, properties_filter_matches_propertyless};
use model_entity::EntityType;
use recursion::CollapsibleExt;
use sqlx::{PgPool, Row};
use std::str::FromStr;

use crate::domain::models::{NotifiedEntity, NotifiedSoupRequest};
use crate::outbound::pg_soup_repo::candidate_gates::{
    PER_CANDIDATE, begin_closed_status_snapshot, channel_gate, channel_thread_gate, chat_gate,
    document_gate, email_gate, implied_conjuncts_sql, includes_channels, includes_chats,
    includes_documents, includes_email_threads, includes_initiatives, includes_projects,
    initiative_gate, project_gate, uuid_guarded,
};
use crate::outbound::pg_soup_repo::expanded::dynamic::needs_closed_task_status_ids;
use crate::outbound::pg_soup_repo::expanded::dynamic::{
    build_notification_state_clause, build_properties_filter, calendar_event_filter_is_impossible,
    properties_filter_can_apply_to,
};
use crate::outbound::pg_soup_repo::type_err;

/// The candidate row's entity id, as the gates see it: the `notified` CTE's
/// derived key (thread root for thread-scoped channel notifications).
pub(super) const ID_SQL: &str = "nc.entity_id";

/// Folds a calendar filter into SQL over the `event` alias. Only the literals
/// [`calendar_filter_supported_by_notified`] admits have a fold; anything
/// else fails closed, since the service already rejected such trees.
///
/// [`calendar_filter_supported_by_notified`]: crate::domain::models::calendar_filter_supported_by_notified
fn build_calendar_event_filter(tree: Option<&Expr<CalendarEventLiteral>>) -> String {
    let Some(tree) = tree else {
        return String::new();
    };
    let sql = tree.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("NOT ({a})"),
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::Id(id)) => {
            format!("event.id = '{id}'")
        }
        filter_ast::ExprFrame::Literal(CalendarEventLiteral::NotificationState(state)) => {
            build_notification_state_clause("event.id", "calendar_event", state)
        }
        filter_ast::ExprFrame::Literal(_) => "FALSE".to_string(),
    });
    format!(" AND {sql}")
}

/// Calendar events are owner- or delegation-scoped, never `entity_access`
/// rows: visible iff the caller owns the event or is delegated the inbox it
/// was synced from. Mirrors the calendar by-ids hydration's access check.
pub(super) fn calendar_event_gate(filter: Option<&EntityFilterAst>) -> String {
    let calendar_filter = filter.and_then(|f| f.calendar_event_filter.as_deref());
    let props_filter = filter.and_then(|f| f.properties_filter.as_deref());
    uuid_guarded(
        ID_SQL,
        format!(
            r#"EXISTS (
                SELECT 1 FROM calendar_events event
                WHERE event.id = {ID_SQL}::uuid
                AND (
                    event.owner_id = $1
                    OR EXISTS (
                        SELECT 1 FROM macro_user_links link
                        WHERE link.link_id = event.source_link_id
                        AND link.primary_macro_id = $1
                    )
                )
                {calendar_fold}
                {props_fold}
            )"#,
            calendar_fold = build_calendar_event_filter(calendar_filter),
            props_fold = build_properties_filter(props_filter, "event.id::text"),
        ),
    )
}

/// Foreign entities are visible through the source they were stored for:
/// the caller themselves or a team they belong to (`$7`/`$8` are the
/// parallel id / auth-entity arrays of those sources). The foreign-entity
/// tree folds in its own crate, which hydration applies in full; the
/// notification-state conjuncts it implies are pre-applied here.
pub(super) fn foreign_entity_gate(filter: Option<&EntityFilterAst>) -> String {
    let implied = implied_conjuncts_sql(
        filter.and_then(|f| f.foreign_entity_filter.as_deref()),
        |literal| match literal {
            ForeignEntityLiteral::NotificationState(state) => Some(
                build_notification_state_clause("fe.id", "foreign_entity", *state),
            ),
            _ => None,
        },
    );
    uuid_guarded(
        ID_SQL,
        format!(
            r#"EXISTS (
                SELECT 1 FROM foreign_entity fe
                WHERE fe.id = {ID_SQL}::uuid
                AND EXISTS (
                    SELECT 1 FROM unnest($7::text[], $8::text[]) AS source(id, auth_entity)
                    WHERE source.id = fe.stored_for_id
                    AND source.auth_entity = fe.stored_for_auth_entity
                )
                {implied}
            )"#
        ),
    )
}

/// The grant row `ea` names one of the viewer's sources. Written as
/// `ea.source_id IN (SELECT ...)` alone this is a join, and Postgres can run
/// it from `user_source_ids`, one `entity_access` probe per source and
/// candidate: it does once it underestimates the viewer's channels, which
/// cost 40,000 buffers per agent-session candidate for a viewer in 15,000
/// channels. Under an `OR` it cannot become a join, so it is a subplan, and
/// each candidate's grants are read by their entity. The subplan hashes the
/// sources only when the planner expects them to fit in `work_mem`, building
/// the hash each time the subplan holding it runs; otherwise it compares each
/// grant row with a materialized source list. `$1` is itself one of the
/// sources, so the `OR` admits nothing more.
const SOURCE_GRANTED_SQL: &str =
    "(ea.source_id = $1 OR ea.source_id IN (SELECT source_id FROM user_source_ids))";

/// Agent sessions are authorized through `entity_access`, whose sources are
/// the same user / channel / team ids the query's `user_source_ids` CTE
/// already collects - the predicate the agent-session leg's own queries use,
/// checked per candidate ([`SOURCE_GRANTED_SQL`], [`PER_CANDIDATE`]).
/// The filter's row predicates the gate can express apply as well, since
/// hydration by id does not re-apply them. A session the viewer follows is
/// shown even while hidden, and readable through its thread's parent, as in
/// the agent-session leg's broad lists.
pub(super) fn agent_session_gate(filter: Option<&EntityFilterAst>) -> String {
    let tree = filter.and_then(|filter| filter.agent_session_filter.as_deref());
    let implied = implied_conjuncts_sql(tree, |literal| match literal {
        AgentSessionLiteral::Source(source) => Some(super::agent_session::source_sql(*source)),
        AgentSessionLiteral::Visibility(visibility) => {
            Some(super::agent_session::visibility_sql(*visibility))
        }
        AgentSessionLiteral::Include
        | AgentSessionLiteral::Id(_)
        | AgentSessionLiteral::Owner(_) => None,
    });
    let matching = if implied.is_empty() {
        String::new()
    } else {
        format!(" AND EXISTS (SELECT 1 FROM agent_session s WHERE s.id = {ID_SQL}::uuid{implied})")
    };
    // IDs come from the typed UUID AST, never raw request text. `only` is an
    // internal refresh constraint and deliberately does not bypass visibility.
    let named = tree
        .map(super::agent_session::explicitly_named_ids)
        .unwrap_or_default()
        .into_iter()
        .map(|id| format!("{ID_SQL}::uuid = '{id}'::uuid"))
        .collect::<Vec<_>>();
    let named = if named.is_empty() {
        "FALSE".to_owned()
    } else {
        named.join(" OR ")
    };
    uuid_guarded(
        ID_SQL,
        format!(
            r#"(EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id = {ID_SQL}::uuid
                AND ea.entity_type = 'agent_session'
                AND {SOURCE_GRANTED_SQL}
                {PER_CANDIDATE}
            ) OR EXISTS (
                SELECT 1 FROM agent_session s
                WHERE s.id = {ID_SQL}::uuid AND {followed} AND {parent_thread}
            )) AND (
                ({named}) OR NOT EXISTS (
                    SELECT 1 FROM agent_session s
                    WHERE s.id = {ID_SQL}::uuid AND s.visibility = 'hidden'
                    AND NOT {followed}
                )
            ){matching}"#,
            followed = super::agent_session::FOLLOWED_SQL,
            parent_thread = super::agent_session::PARENT_THREAD_GRANT_SQL,
        ),
    )
}

/// Agent sessions are off unless the request opts in, exactly as the
/// agent-session leg decides it for the other feeds: an explicit `Include`,
/// or naming ids/owners.
fn includes_agent_sessions(filter: Option<&EntityFilterAst>) -> bool {
    filter
        .and_then(|f| f.agent_session_filter.as_deref())
        .is_some_and(|tree: &Expr<AgentSessionLiteral>| super::agent_session::opted_in(tree))
}

/// A foreign-entity tree that can never match: the nil-id opt-out the client
/// sends for entity types a view does not reference.
fn foreign_entity_filter_is_impossible(tree: Option<&Expr<ForeignEntityLiteral>>) -> bool {
    tree.is_some_and(|expr| {
        expr.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => a || b,
            filter_ast::ExprFrame::Or(a, b) => a && b,
            filter_ast::ExprFrame::Not(_) => false,
            filter_ast::ExprFrame::Literal(ForeignEntityLiteral::Id(id)) => id.is_nil(),
            filter_ast::ExprFrame::Literal(_) => false,
        })
    })
}

/// Which entity types this request can include. Soup-folded types drop when
/// their own filter can never match or an active properties filter can never
/// match them; domain-hydrated types additionally need their leg to be
/// active for the request.
pub(super) fn included_types(req: &NotifiedSoupRequest<'_>) -> Vec<&'static str> {
    let props = req.filter.and_then(|f| f.properties_filter.as_deref());
    let propertyless_ok = props.is_none_or(properties_filter_matches_propertyless);
    let mut types = Vec::with_capacity(8);
    if includes_documents(req.filter) {
        types.push(EntityType::Document.into());
    }
    if includes_chats(req.filter) {
        types.push(EntityType::Chat.into());
    }
    if includes_initiatives(req.filter) {
        types.push(EntityType::Initiative.into());
    }
    if includes_projects(req.filter) {
        types.push(EntityType::Project.into());
    }
    if req.hydratable.channels && includes_channels(req.filter) {
        types.push(EntityType::Channel.into());
    }
    if req.hydratable.channel_threads && propertyless_ok {
        types.push(EntityType::ChannelMessage.into());
    }
    if req.hydratable.email_threads && includes_email_threads(req.filter, req.link_ids) {
        types.push(EntityType::EmailThread.into());
    }
    if !calendar_event_filter_is_impossible(
        req.filter.and_then(|f| f.calendar_event_filter.as_deref()),
    ) && properties_filter_can_apply_to(props, &[PropertyEntityType::CalendarEvent])
    {
        types.push(EntityType::CalendarEvent.into());
    }
    // Foreign entities carry no properties, so the filter is
    // settled type-wide like it is for channels.
    if req.hydratable.foreign_entities
        && propertyless_ok
        && !req.foreign_entity_sources.is_empty()
        && !foreign_entity_filter_is_impossible(
            req.filter.and_then(|f| f.foreign_entity_filter.as_deref()),
        )
    {
        types.push(EntityType::ForeignEntity.into());
    }
    // Agent sessions hydrate through the main by-ids query like documents,
    // but are opt-in by filter and carry no properties.
    if includes_agent_sessions(req.filter) && propertyless_ok {
        types.push(EntityType::AgentSession.into());
    }
    types
}

// Entity-specific AST gates make this genuinely dynamic SQL, so a static SQLx
// macro cannot check the whole statement. Keep request values bound below and
// generate the gates through the existing typed filter builders.
fn build_query(filter: Option<&EntityFilterAst>) -> String {
    format!(
        include_str!("notified/query.sql"),
        document_gate = document_gate(
            ID_SQL,
            filter,
            filter
                .filter(|filter| needs_closed_task_status_ids(filter))
                .map(|_| 9)
        ),
        chat_gate = chat_gate(ID_SQL, filter),
        project_gate = project_gate(ID_SQL, filter),
        initiative_gate = initiative_gate(ID_SQL, filter),
        channel_gate = channel_gate(ID_SQL, filter),
        channel_thread_gate = channel_thread_gate(ID_SQL, filter),
        email_gate = email_gate(ID_SQL, filter),
        calendar_event_gate = calendar_event_gate(filter),
        foreign_entity_gate = foreign_entity_gate(filter),
        agent_session_gate = agent_session_gate(filter),
    )
}

/// Fetches one page of notified-at candidates.
///
/// Shape: the user's live notifications collapse to one row per derived
/// entity key using its maximum notification timestamp. No other column from
/// the latest notification is needed, so grouping avoids sorting every
/// notification for a row-number window. The fenced subquery orders and
/// keysets these aggregates (never the raw notifications); the outer query
/// gates those per entity type on existence/deletion/access and the
/// soup-owned filters in that order until `LIMIT` is met. The `OFFSET 0`
/// fence keeps the gates outside the dedupe and the inner order intact, so
/// the planner neither pushes the gates down onto every notification nor
/// re-sorts after them.
///
/// `user_notification.created_at` is a naive `TIMESTAMP` written in UTC, so
/// the keyset binds and the returned value stay naive and are re-tagged as
/// UTC here rather than round-tripped through the session time zone.
#[tracing::instrument(err, skip(db, req))]
pub(super) async fn notified_soup_page(
    db: &PgPool,
    req: NotifiedSoupRequest<'_>,
) -> Result<Vec<NotifiedEntity>, sqlx::Error> {
    let types = included_types(&req);
    if types.is_empty() {
        return Ok(Vec::new());
    }

    let (mut category_transaction, closed_status_ids) =
        begin_closed_status_snapshot(db, req.filter).await?;

    let sql = build_query(req.filter);

    let after_ts = req.after.as_ref().map(|a| a.notified_at.naive_utc());
    let after_id = req.after.map(|a| a.entity_id);
    let source_ids: Vec<&str> = req
        .foreign_entity_sources
        .iter()
        .map(|source| source.id.as_str())
        .collect();
    let source_auth_entities: Vec<&str> = req
        .foreign_entity_sources
        .iter()
        .map(|source| source.auth_entity.as_str())
        .collect();

    let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(sql);
    let query = builder
        .build()
        .bind(req.user_id.as_ref())
        .bind(&types)
        .bind(after_ts)
        .bind(after_id)
        .bind(req.link_ids)
        .bind(req.limit as i64)
        .bind(&source_ids)
        .bind(&source_auth_entities);
    let query = if category_transaction.is_some() {
        query.bind(&closed_status_ids)
    } else {
        query
    };
    let query = query
        // Unnamed statement, same reasoning as the expanded dynamic query:
        // the SQL text varies per filter shape, so a cached prepared
        // statement is rarely reused but would flip to a generic plan.
        .persistent(false)
        .try_map(|row: sqlx::postgres::PgRow| {
            let entity_type: String = row.try_get("entity_type")?;
            let entity_id: String = row.try_get("entity_id")?;
            let notified_at: chrono::NaiveDateTime = row.try_get("notified_at")?;
            let entity_type = EntityType::from_str(&entity_type).map_err(type_err)?;
            Ok(NotifiedEntity {
                entity: entity_type.with_entity_string(entity_id),
                notified_at: notified_at.and_utc(),
            })
        });
    if let Some(mut transaction) = category_transaction.take() {
        let rows = query.fetch_all(&mut *transaction).await?;
        transaction.commit().await?;
        Ok(rows)
    } else {
        query.fetch_all(db).await
    }
}

#[cfg(test)]
mod test;
