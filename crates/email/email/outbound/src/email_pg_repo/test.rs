mod all_mail;
mod attachment_filter;
mod crm_scope_dynamic_query;
mod crm_team_read;
mod draft;
mod dynamic_query;
mod folders;
mod imap_sender_name;
mod importance_pagination;
mod inbox_viewed_sort;
mod label_filter;
mod label_readers;
mod labels;
mod link;
mod mail_tab_projection;
mod markdown_body;
mod message;
mod owned_address_read;
mod preview;
mod project;
mod project_scope_dynamic_query;
mod recipient_order;
mod recipient_scores;
mod reminder_collection;
mod scheduled;
mod scheduled_trash;
mod send_attempt;
mod sender_names;
mod senders;
mod sending_inbox;
mod settings;
mod shared_thread_reply;
mod signal_flag;
mod subject_filter;
mod thread;
mod thread_archive;
mod thread_labels;
mod thread_lookup;
mod thread_redirect;
mod thread_unread;

use std::sync::Arc;

use super::*;
use chrono::{TimeZone, Utc};
use email_core::models::{LabelType, PreviewView, PreviewViewStandardLabel};
use email_core::ports::EmailRepo;
use filter_ast::Expr;
use item_filters::ast::date::DateLiteral;
use item_filters::ast::email::{Email, EmailLiteral};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::email::EmailStr;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{Cursor, CursorVal, Query, SimpleSortMethod};
use sqlx::{PgPool, Pool, Postgres};
use uuid::Uuid;

/// The person whose inbox most fixtures describe, read from the fixture, and
/// whose labels that inbox holds.
async fn inbox_owner(pool: &PgPool) -> MacroUserIdStr<'static> {
    let owner = sqlx::query_scalar!(
        "SELECT macro_id FROM email_links WHERE id = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'"
    )
    .fetch_one(pool)
    .await
    .expect("the fixture has the first inbox");
    MacroUserIdStr::parse_from_str(&owner)
        .expect("the fixture's owner is a person")
        .into_owned()
}

/// Recomputes `is_signal` for every fixture thread via the real sync
/// function, so importance tests exercise the heuristic → flag → query chain
/// end-to-end instead of trusting hand-written fixture verdicts.
async fn sync_all_signal_flags(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    let thread_ids: Vec<Uuid> = sqlx::query_scalar!("SELECT id FROM email_threads")
        .fetch_all(pool)
        .await?;
    let mut conn = pool.acquire().await?;
    for id in thread_ids {
        super::thread::sync_thread_signal_flag(&mut conn, id).await?;
    }
    Ok(())
}

mod followup;
