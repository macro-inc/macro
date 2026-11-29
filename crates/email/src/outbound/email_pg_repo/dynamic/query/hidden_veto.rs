//! The part of the per-thread CRM check (`crm_fut` in `entity_access`'s
//! `thread_access.rs`) that Team reads restate beside
//! `crm_email_thread_allowed`: a teammate's thread is left out when any
//! participant outside the reader's own domain, in any message, drafts
//! included, is a contact of the team whose company has email sync off, or,
//! for a plain member, a contact the team hides or a contact of a company it
//! hides. The reader's own inboxes are not checked: they read their own mail
//! without the CRM.
//!
//! [`push_ctes`] resolves once per page the vetoed addresses
//! (`hidden_veto_addresses`) and their contacts in each read teammate's
//! inbox (`hidden_veto`); [`passes`] then tests a thread's senders and
//! recipients against those contacts by hashed membership, and only in an
//! inbox that holds one. A message lists only its own inbox's contacts, so
//! that set is complete. The addresses come from the sync-off and hidden
//! companies' partial indexes and, as no index lists a team's hidden
//! contacts, from the team's contacts read once per page. Testing each
//! thread's participants against the CRM instead, as `crm_fut` does for one
//! thread, cost several times the page.

use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

/// `AND` whether the thread aliased `thread` (its `id` and `link_id`) passes
/// the reader's veto.
pub(super) fn passes(thread: &str) -> String {
    include_str!("hidden_veto/passes.sql")
        .trim_end()
        .replace("{thread}", thread)
}

/// Where [`push_ctes`] finds the inboxes whose threads it checks.
pub(super) enum Inboxes<'a> {
    /// The `link_id`s of an earlier CTE of the same `WITH` list.
    Cte(&'a str),
    /// Every member's primary inbox in the team.
    Team,
}

/// `hidden_veto_inboxes` (the checked inboxes: `inboxes` less the reader's
/// own) and `hidden_veto` (their contacts that veto a thread), for a `WITH`
/// list.
pub(super) fn push_ctes(
    builder: &mut QueryBuilder<'static, Postgres>,
    team_id: Uuid,
    user_id: &str,
    own_links: &[Uuid],
    inboxes: Inboxes<'_>,
) {
    builder.push("hidden_veto_inboxes AS MATERIALIZED (\n            ");
    match inboxes {
        Inboxes::Cte(name) => {
            builder.push(format!(
                "SELECT link_id FROM {name} WHERE NOT link_id = ANY("
            ));
        }
        Inboxes::Team => {
            builder.push(
                r#"SELECT l.id AS link_id FROM team_user member
            JOIN email_links l ON l.macro_id = member.user_id
            WHERE member.team_id = "#,
            );
            builder.push_bind(team_id);
            builder.push(" AND l.is_primary AND l.deleting_at IS NULL AND NOT l.id = ANY(");
        }
    }
    builder.push_bind(own_links.to_vec());
    builder.push(
        r#")
        ),
        hidden_veto_addresses AS MATERIALIZED (
"#,
    );
    builder.push(include_str!("hidden_veto/addresses.sql").trim_end());
    builder.push("\n              AND reader.team_id = ");
    builder.push_bind(team_id);
    builder.push(" AND reader.user_id = ");
    builder.push_bind(user_id.to_owned());
    builder.push(
        r#"
        ),
        hidden_veto AS MATERIALIZED (
            SELECT ec.link_id, ec.id AS contact_id
            FROM hidden_veto_inboxes inbox
            CROSS JOIN hidden_veto_addresses vetoed
            JOIN email_contacts ec
              ON ec.link_id = inbox.link_id AND lower(ec.email_address) = vetoed.email
        )"#,
    );
}
