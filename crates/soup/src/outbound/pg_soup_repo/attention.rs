//! The attention candidate query behind Home's work feed and the
//! notifications inbox: one keyset-paginated page merging the viewer's
//! attention (the newest pending, i.e. unseen or seen, notification) with,
//! when asked, their own work (latest activity they did themselves that
//! counts as work; an agent's work for them does not), newest first.
//!
//! An item's place in the feed is `sort_at = max(attention_at, touched_at)`.
//! The query runs two streams, each ordered by its own timestamp: the
//! attention stream keeps a candidate only when its own work is not newer,
//! and the own-work stream only when its attention is not at least as new.
//! Every candidate is therefore emitted by exactly one stream, at its
//! `sort_at`, so merging the two ordered streams and taking the first `limit`
//! rows is the page — no candidate repeats across pages and none is skipped.
//!
//! [`AttentionKeying`] decides which candidate a notification places.
//! `ThreadScoped` shares the notified-at feed's keying (thread-scoped channel
//! notifications become `channel_message` candidates on their thread root);
//! `FiledEntity` keys every notification to the entity it is filed under, so
//! a channel and all its threads are one candidate. Both share the per-type
//! gates and one attention condition: an email thread's attention lasts only
//! while the thread is in the inbox (mail's own notion of done).
//!
//! Done notifications never place an item, so the query reads only the
//! viewer's pending ones, once, and both streams look attention up there.
//! A read restricted to known items reads only those items' pending
//! notifications when the keying allows it (see [`pending`]).
//! It also reads them only back to a floor: a full page of own work holds
//! `limit` items placed at or after its oldest touch, so nothing placed
//! earlier can reach the page. Reading every notification instead made a
//! viewer with a long history pay for all of it on each page.
//!
//! Like the notified-at feed, channel, channel-thread, email and
//! foreign-entity filter trees fold in their own domains, so the service
//! drops candidates their hydration legs reject and refills from the next
//! page; a short page here still means the feed is exhausted.

use activity::{Action, Actor};
use cowlike::CowLike;
use item_filters::ast::properties::properties_filter_matches_propertyless;
use model_entity::EntityType;
use sqlx::{PgPool, Row};
use std::str::FromStr;

use crate::domain::models::{
    AttentionCandidate, AttentionCandidateRequest, AttentionKeying, NotifiedSoupRequest,
};
use crate::outbound::pg_soup_repo::candidate_gates::{
    begin_closed_status_snapshot, channel_gate, channel_thread_gate, chat_gate, document_gate,
    email_gate, initiative_gate, project_gate, uuid_guarded,
};
use crate::outbound::pg_soup_repo::expanded::dynamic::needs_closed_task_status_ids;
use crate::outbound::pg_soup_repo::harness::harness_gate;
use crate::outbound::pg_soup_repo::notified::{
    ID_SQL, agent_session_gate, calendar_event_gate, foreign_entity_gate, included_types,
};
use crate::outbound::pg_soup_repo::team::team_gate;
use crate::outbound::pg_soup_repo::touched::non_touch_tags_sql;
use crate::outbound::pg_soup_repo::type_err;

/// Every type an attention feed can surface, in the order the notified-at
/// feed decides them, then the CRM records, runtimes and teams only attention
/// feeds list. Runtimes and teams carry no properties, so a properties filter
/// rules them out.
fn requested_types<'a>(req: &AttentionCandidateRequest<'a>) -> Vec<&'static str> {
    let notified = NotifiedSoupRequest {
        user_id: req.user_id.copied(),
        limit: req.limit,
        after: None,
        filter: req.filter,
        link_ids: req.link_ids,
        foreign_entity_sources: req.foreign_entity_sources,
        hydratable: req.hydratable,
    };
    let requested: Vec<&'static str> = req.types.iter().map(|t| (*t).into()).collect();
    let crm: &[&'static str] = if req.crm {
        &[EntityType::CrmCompany.into(), EntityType::CrmContact.into()]
    } else {
        &[]
    };
    let propertyless_ok = req
        .filter
        .and_then(|filter| filter.properties_filter.as_deref())
        .is_none_or(properties_filter_matches_propertyless);
    // Teams carry no properties either.
    let propertyless: &[&'static str] = if propertyless_ok {
        &[EntityType::Harness.into(), EntityType::Team.into()]
    } else {
        &[]
    };
    included_types(&notified)
        .into_iter()
        .chain(crm.iter().copied())
        .chain(propertyless.iter().copied())
        .filter(|entity_type| requested.contains(entity_type))
        .collect()
}

/// The `crm_companies` row aliased `alias` is visible to the viewer: its
/// viewer belongs to its team and the company is not hidden. Mailbox
/// contribution consent does not control record visibility.
fn visible_crm_record(alias: &str) -> String {
    format!(
        r#"NOT {alias}.hidden
            AND EXISTS (
                SELECT 1 FROM team_user tu
                WHERE tu.team_id = {alias}.team_id
                AND tu.user_id = $1
                AND (tu.crm_access OR tu.team_role <> 'member')
            )"#
    )
}

fn crm_company_gate() -> String {
    uuid_guarded(
        ID_SQL,
        format!(
            r#"EXISTS (
                SELECT 1 FROM crm_companies c
                WHERE c.id = {ID_SQL}::uuid
                AND {visible}
            )"#,
            visible = visible_crm_record("c"),
        ),
    )
}

/// A contact belongs to its team directly, and its company is optional; a
/// hidden company still hides the contacts it has.
fn crm_contact_gate() -> String {
    uuid_guarded(
        ID_SQL,
        format!(
            r#"EXISTS (
                SELECT 1 FROM crm_contacts ct
                LEFT JOIN crm_companies c ON c.id = ct.company_id
                WHERE ct.id = {ID_SQL}::uuid
                AND NOT COALESCE(c.hidden, FALSE)
                AND {visible}
            )"#,
            visible = visible_crm_record("ct"),
        ),
    )
}

/// An email thread's attention lasts while the thread is in the inbox: mail
/// done is archive, independent of the thread's notification states.
fn email_inbox_gate() -> String {
    uuid_guarded(
        ID_SQL,
        format!(
            r#"EXISTS (
                SELECT 1 FROM email_threads inbox
                WHERE inbox.id = {ID_SQL}::uuid
                AND inbox.inbox_visible
            )"#
        ),
    )
}

/// Whether the `activity_events` row aliased `alias` is the viewer's own work:
/// any action but a view that they did themselves, except that an email
/// thread is only worked on by sending from it. Archiving, starring, labeling
/// and moving a thread record edits, and done itself archives, so counting
/// them would bring every completed email back as own work.
///
/// What an agent did for the viewer is the agent's work, not theirs: a bot
/// acting on their behalf, or any write made inside an agent session's
/// code-mode invocation (a correlation is recorded, whatever the actor). The
/// one bot whose work for them counts is the system bot, which writes only
/// the starter documents and support channel a new account starts with.
///
/// The actor is matched against bot ids, not compared with the subject:
/// Postgres has no statistics for a comparison between two columns, and its
/// fixed guess made the planner read a heavy viewer's whole history.
fn own_work(alias: &str) -> String {
    let sent: &'static str = Action::Sent.into();
    let system = Actor::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID);
    format!(
        "({alias}.actor_id NOT LIKE '{bots}|%' OR {alias}.actor_id = '{system}') \
         AND {alias}.agent_correlation_id IS NULL \
         AND {alias}.action NOT IN ({views}) \
         AND ({alias}.entity_type <> 'email_thread' OR {alias}.action = '{sent}')",
        bots = bot_id::BOT_STORAGE_PREFIX,
        system = system.as_ref(),
        views = non_touch_tags_sql(),
    )
}

/// The viewer's latest own work on each item, as `(entity_type, entity_id,
/// touched_at)` rows, newest first and before access gates.
///
/// A whole feed walks the viewer's activity. A read of known items looks up
/// each item's latest work instead (`own_work_latest_only.sql`), for the same
/// reason as [`pending`]: recomputes run on every realtime change, and a
/// viewer with a long history would otherwise pay for all of it each time.
fn own_work_latest(req: &AttentionCandidateRequest<'_>) -> String {
    match req.only {
        Some(_) => format!(
            include_str!("attention/own_work_latest_only.sql"),
            own_work_ae = own_work("ae"),
        ),
        None => format!(
            include_str!("attention/own_work_latest.sql"),
            own_work_ae = own_work("ae"),
            own_work_newer = own_work("newer"),
        ),
    }
}

/// Whether the `notification` row `n` places the `channel_message` candidate
/// named by its secondary item rather than the entity it is filed under.
fn thread_keyed(keying: AttentionKeying) -> &'static str {
    match keying {
        AttentionKeying::ThreadScoped => {
            "(n.event_item_type = 'channel' AND n.secondary_event_item_type = 'channel_message')"
        }
        AttentionKeying::FiledEntity => "FALSE",
    }
}

/// The viewer's pending notifications as `(entity_type, entity_id,
/// attention_at)` rows, one per candidate.
///
/// A whole feed reads every pending notification of the viewer's. A read of
/// known items reads only those items' notifications instead: recomputes run
/// on every realtime change, and a viewer with a long pending history would
/// otherwise pay for all of it each time. Under thread-scoped keying a thread
/// key is reached through the notifications naming it as their secondary item
/// (`pending_only_thread.sql`): a thread's own history, never the viewer's
/// other notifications on its channel. A probe reads none of them (see
/// [`probe_skips_pending`]).
fn pending(req: &AttentionCandidateRequest<'_>) -> String {
    match (req.assume_attention, req.only, req.keying) {
        (false, Some(_), AttentionKeying::FiledEntity) => {
            include_str!("attention/pending_only.sql").to_string()
        }
        (false, Some(_), AttentionKeying::ThreadScoped) => format!(
            include_str!("attention/pending_only_thread.sql"),
            thread_keyed = thread_keyed(req.keying),
        ),
        _ => format!(
            include_str!("attention/pending.sql"),
            thread_keyed = thread_keyed(req.keying),
            probe_skips_pending = probe_skips_pending(req.assume_attention),
        ),
    }
}

/// Where the attention stream reads candidates from: the viewer's pending
/// notifications, or, when probing, each `only` key as if a notification
/// about it were pending now. Normal pages read `pending`, so their SQL is
/// unchanged by the probe.
fn attention_source(assume_attention: bool) -> &'static str {
    if assume_attention {
        r#"(
                SELECT k.entity_type, k.entity_id, now() AS attention_at
                FROM only_keys k
                WHERE k.entity_type = ANY($2)
            ) assumed"#
    } else {
        "pending"
    }
}

/// A probe never reads the viewer's pending notifications: whether the probed
/// item would be listed does not depend on them. Emptying `pending` keeps the
/// probe's cost flat however many the viewer has, and keeps the planner's
/// estimate low enough that Postgres does not JIT-compile the query (which
/// cost a viewer with 50,000 pending notifications about 225 ms a probe).
/// Normal pages get an empty string, so their SQL is unchanged.
fn probe_skips_pending(assume_attention: bool) -> &'static str {
    if assume_attention { " AND FALSE" } else { "" }
}

fn build_query(req: &AttentionCandidateRequest<'_>) -> String {
    let filter = req.filter;
    format!(
        include_str!("attention/query.sql"),
        pending = pending(req),
        attention_source = attention_source(req.assume_attention),
        own_work_latest = own_work_latest(req),
        own_work_ae = own_work("ae"),
        email_inbox_gate = email_inbox_gate(),
        document_gate = document_gate(
            ID_SQL,
            filter,
            filter
                .filter(|filter| needs_closed_task_status_ids(filter))
                .map(|_| 12)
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
        crm_company_gate = crm_company_gate(),
        crm_contact_gate = crm_contact_gate(),
        harness_gate = harness_gate(),
        team_gate = team_gate(),
    )
}

/// Fetches one page of attention feed candidates.
///
/// `user_notification.created_at` is a naive `TIMESTAMP` written in UTC; the
/// query converts it to `timestamptz` so attention and activity timestamps
/// compare and paginate on one clock.
#[tracing::instrument(err, skip(db, req))]
pub(super) async fn attention_soup_page(
    db: &PgPool,
    req: AttentionCandidateRequest<'_>,
) -> Result<Vec<AttentionCandidate>, sqlx::Error> {
    let types = requested_types(&req);
    if types.is_empty() {
        return Ok(Vec::new());
    }

    let (mut category_transaction, closed_status_ids) =
        begin_closed_status_snapshot(db, req.filter).await?;

    let sql = build_query(&req);

    let after_ts = req.after.as_ref().map(|a| a.sort_at);
    let after_id = req.after.as_ref().map(|a| a.entity_id.clone());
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
    let (only_types, only_ids): (Option<Vec<&str>>, Option<Vec<&str>>) = match req.only {
        Some(only) => (
            Some(only.iter().map(|e| e.entity_type.into()).collect()),
            Some(only.iter().map(|e| e.entity_id.as_ref()).collect()),
        ),
        None => (None, None),
    };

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
        .bind(&source_auth_entities)
        .bind(req.own_work)
        .bind(only_types)
        .bind(only_ids);
    let query = if category_transaction.is_some() {
        query.bind(&closed_status_ids)
    } else {
        query
    };
    let query = query
        // Unnamed statement, same reasoning as the other candidate queries:
        // the SQL text varies per filter shape.
        .persistent(false)
        .try_map(|row: sqlx::postgres::PgRow| {
            let entity_type: String = row.try_get("entity_type")?;
            let entity_id: String = row.try_get("entity_id")?;
            let entity_type = EntityType::from_str(&entity_type).map_err(type_err)?;
            Ok(AttentionCandidate {
                entity: entity_type.with_entity_string(entity_id),
                attention_at: row.try_get("attention_at")?,
                touched_at: row.try_get("touched_at")?,
                sort_at: row.try_get("sort_at")?,
            })
        });

    if req.only.is_none() {
        if let Some(mut transaction) = category_transaction.take() {
            let rows = query.fetch_all(&mut *transaction).await?;
            transaction.commit().await?;
            return Ok(rows);
        }
        return query.fetch_all(db).await;
    }
    // A read of known items runs on every live change, on the primary for
    // the feeds' recomputes. Its keys bound it (`pending_only*.sql`,
    // `own_work_latest_only.sql`), so it costs what they hold however much
    // the viewer does; a plan gone wrong must still not run on.
    let mut transaction = match category_transaction {
        Some(transaction) => transaction,
        None => db.begin().await?,
    };
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let candidates = query.fetch_all(&mut *transaction).await?;
    transaction.commit().await?;
    Ok(candidates)
}

#[cfg(test)]
mod test;
