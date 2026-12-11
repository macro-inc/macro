//! A deleted CRM record's discussion waits in the CRM Trash under a parked
//! parent type and comes back with the record, inside the CRM domain's
//! transaction. Message ids, threads, replies, edits, attachments, deletions
//! and read state are untouched. When the Trash copy goes, a trigger on it
//! deletes the parked discussion (`trg_purge_parked_crm_discussions`).

#[cfg(test)]
mod test;

use sqlx::PgConnection;
use uuid::Uuid;

use crate::record_merge::MergedParent;

fn live_type(parent: MergedParent) -> &'static str {
    match parent {
        MergedParent::CrmCompany => "crm_company",
        MergedParent::CrmContact => "crm_contact",
    }
}

fn parked_type(parent: MergedParent) -> &'static str {
    match parent {
        MergedParent::CrmCompany => "crm_company_removed",
        MergedParent::CrmContact => "crm_contact_removed",
    }
}

/// Park every discussion message and thread on `records`, which are about to
/// be deleted, so their deletion cascades none of it. Returns how many
/// messages were parked.
#[tracing::instrument(
    name = "messages.park_crm_discussions",
    skip_all,
    fields(parent = live_type(parent), records = records.len(), messages = tracing::field::Empty),
    err
)]
pub async fn park_discussions_in(
    conn: &mut PgConnection,
    parent: MergedParent,
    records: &[Uuid],
) -> Result<u64, sqlx::Error> {
    let moved = reparent_in(conn, live_type(parent), parked_type(parent), records).await?;
    tracing::Span::current().record("messages", moved);
    Ok(moved)
}

/// Put the parked discussions of `records` back on them. The records must
/// exist again. Returns how many messages came back.
#[tracing::instrument(
    name = "messages.restore_crm_discussions",
    skip_all,
    fields(parent = live_type(parent), records = records.len(), messages = tracing::field::Empty),
    err
)]
pub async fn restore_discussions_in(
    conn: &mut PgConnection,
    parent: MergedParent,
    records: &[Uuid],
) -> Result<u64, sqlx::Error> {
    let moved = reparent_in(conn, parked_type(parent), live_type(parent), records).await?;
    tracing::Span::current().record("messages", moved);
    Ok(moved)
}

/// Messages and their thread rows change in one statement: the thread's key
/// to its root is checked at the statement's end, so neither side is ever
/// seen without the other.
async fn reparent_in(
    conn: &mut PgConnection,
    from: &str,
    to: &str,
    records: &[Uuid],
) -> Result<u64, sqlx::Error> {
    if records.is_empty() {
        return Ok(0);
    }
    let records: Vec<String> = records.iter().map(Uuid::to_string).collect();
    let moved = sqlx::query_scalar!(
        r#"WITH old_messages AS MATERIALIZED (
               SELECT id FROM comms_messages
               WHERE parent_entity_type = $1 AND parent_entity_id = ANY($3)
               ORDER BY id
               FOR UPDATE
           ), old_threads AS MATERIALIZED (
               SELECT root_id FROM comms_message_threads
               WHERE parent_entity_type = $1 AND parent_entity_id = ANY($3)
               ORDER BY root_id
               FOR UPDATE
           ), messages AS (
               UPDATE comms_messages m SET parent_entity_type = $2
               FROM old_messages o WHERE m.id = o.id
               RETURNING m.id
           ), threads AS (
               UPDATE comms_message_threads t SET parent_entity_type = $2
               FROM old_threads o WHERE t.root_id = o.root_id AND t.parent_entity_type = $1
           )
           SELECT count(*) AS "moved!" FROM messages"#,
        from,
        to,
        &records,
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(u64::try_from(moved).unwrap_or_default())
}
