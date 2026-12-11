//! The part of the per-thread CRM check (`crm_fut` in `entity_access`'s
//! `thread_access.rs`) that Team reads restate beside
//! `crm_email_thread_allowed`: a teammate's thread is left out when no
//! message that isn't a draft names anyone outside the reader's own domain,
//! or when any participant outside that domain, in any message, drafts
//! included, is a contact of the team whose company has email sync off, or,
//! for a plain member, a contact the team hides or a contact of a company it
//! hides. The reader's own inboxes are not checked: they read their own mail
//! without the CRM. Macro's sign-in mail never reaches this check: its
//! threads carry `email_threads.hidden_reason`, and every Team read stream
//! skips them first, the reader's own included.
//!
//! [`push_ctes`] resolves those addresses once per page
//! (`hidden_veto_addresses`), from the sync-off and hidden companies'
//! partial indexes and, as no index lists a team's hidden contacts, from the
//! team's contacts. [`push_passes`] then tests each checked thread's senders
//! and recipients, fetched by primary key as the privacy rule fetches them,
//! against that set by hashed membership, so a page costs its threads'
//! participants however many addresses the team hides or inboxes it reads.

use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

/// `hidden_veto_addresses`, the lowercased addresses that veto a teammate's
/// thread for `user_id`, and `hidden_veto_reader`, that reader's email
/// domain, for a `WITH` list (no leading comma).
pub(super) fn push_ctes(
    builder: &mut QueryBuilder<'static, Postgres>,
    team_id: Uuid,
    user_id: &str,
) {
    builder.push("hidden_veto_addresses AS MATERIALIZED (\n");
    builder.push(include_str!("hidden_veto/addresses.sql").trim_end());
    builder.push("\n              AND reader.team_id = ");
    builder.push_bind(team_id);
    builder.push(" AND reader.user_id = ");
    builder.push_bind(user_id.to_owned());
    builder.push("\n        ),\n        hidden_veto_reader AS MATERIALIZED (");
    builder.push("\n            SELECT split_part(lower(");
    builder.push_bind(user_id.to_owned());
    builder.push("), '@', 2) AS domain\n        )");
}

/// `AND` whether the thread aliased `thread` (its `id` and `link_id`) passes
/// the reader's veto: it is in one of `own_links`, or a message that isn't a
/// draft names someone outside the reader's domain and no message names a
/// vetoed address.
pub(super) fn push_passes(
    builder: &mut QueryBuilder<'static, Postgres>,
    thread: &str,
    own_links: &[Uuid],
) {
    builder.push(format!(
        "\n                  AND (\n                      {thread}.link_id = ANY("
    ));
    builder.push_bind(own_links.to_vec());
    builder.push(
        include_str!("hidden_veto/passes.sql")
            .trim_end()
            .replace("{thread}", thread),
    );
}
