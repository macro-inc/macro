//! The part of the per-thread CRM check (`crm_fut` in `entity_access`'s
//! `thread_access.rs`) that Team reads restate beside
//! `crm_email_thread_allowed`: a teammate's thread is left out when any
//! participant outside the reader's own domain, in any message, drafts
//! included, is a contact of the team whose company has email sync off, or,
//! for a plain member, a contact the team hides or a contact of a company it
//! hides. The reader's own inboxes are not checked: they read their own mail
//! without the CRM.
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

/// `hidden_veto_addresses` and `hidden_veto_domains`, the lowercased addresses
/// and company domain suffixes that veto a teammate's thread for `user_id`, for
/// a `WITH` list (no leading comma).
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
    builder.push("\n        ),\n        hidden_veto_domains AS MATERIALIZED (\n");
    builder.push(include_str!("hidden_veto/domains.sql").trim_end());
    builder.push("\n              AND reader.team_id = ");
    builder.push_bind(team_id);
    builder.push(" AND reader.user_id = ");
    builder.push_bind(user_id.to_owned());
    builder.push("\n        )");
}

/// `AND` whether the thread aliased `thread` (its `id` and `link_id`) passes
/// the reader's veto: it is in one of `own_links`, or no message names a
/// vetoed address or domain suffix outside the reader's login domain.
pub(super) fn push_passes(
    builder: &mut QueryBuilder<'static, Postgres>,
    thread: &str,
    own_links: &[Uuid],
    user_id: &str,
) {
    let reader_domain = user_id
        .split_once('@')
        .map_or_else(String::new, |(_, domain)| domain.to_ascii_lowercase());
    builder.push(format!(
        "\n                  AND (\n                      {thread}.link_id = ANY("
    ));
    builder.push_bind(own_links.to_vec());
    builder.push(include_str!("hidden_veto/passes.sql").replace("{thread}", thread));
    builder.push_bind(reader_domain);
    builder.push("\n");
    builder.push(include_str!("hidden_veto/passes_tail.sql").trim_end());
}
