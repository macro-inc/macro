//! Contact and recipient reads. Each statement runs on the pool or
//! connection the caller passes; what the read keeps of its rows is
//! [`email_contacts_core::reads`].

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use email_contacts_core::reads::{self, ThreadSender};
pub use email_contacts_core::reads::{ContactDisplayNameRow, CrmContactRange, ThreadContactsMap};
use email_types::db;
use email_types::service::address;
use sqlx::PgPool;
use sqlx::types::Uuid;
use std::collections::{HashMap, HashSet};

/// fetch message sender from db
#[tracing::instrument(skip(executor), err)]
pub async fn get_sender_by_message_id<'e, E>(
    executor: E,
    message_id: Uuid,
) -> Result<Option<db::contact::Contact>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let result = sqlx::query_as!(
        db::contact::Contact,
        r#"
            SELECT
                c.id,
                c.link_id,
                c.email_address,
                COALESCE(m.from_name, c.name) as "name", -- name from message overrides contact name
                c.original_photo_url,
                c.sfs_photo_url,
                c.created_at,
                c.updated_at
            FROM email_messages m
            INNER JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.id = $1
            AND m.from_contact_id IS NOT NULL
        "#,
        message_id
    )
    .fetch_optional(executor)
    .await?;

    Ok(result)
}

/// The sender contacts of `message_ids`, keyed by contact id.
#[tracing::instrument(skip(executor), err)]
pub async fn get_senders_contacts_map<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> Result<HashMap<Uuid, db::contact::Contact>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let db_contacts = fetch_sender_contacts_by_message_ids(executor, message_ids).await?;

    // Convert Vec<Contact> to HashMap<Uuid, Contact>
    let contacts_map = db_contacts.into_iter().map(|c| (c.id, c)).collect();

    Ok(contacts_map)
}

// Temporary struct needed because query_as! cannot directly map joined results
// into two separate structs easily within the macro itself.
struct RecipientQueryResult {
    message_id: Uuid,
    id: Uuid,
    link_id: Uuid,
    email_address: String,
    name: Option<String>,
    original_photo_url: Option<String>,
    sfs_photo_url: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    recipient_type: db::address::EmailRecipientType,
}

/// One row per sent-message recipient on `link_id`, with the
/// `(email, name, first_at, last_at)` shape ready to turn into CRM
/// population requests. `first_at` / `last_at` are
/// `MIN(internal_date_ts)` / `MAX(internal_date_ts)` over the contact's
/// matching messages — so a single populate job per contact carries
/// the full known activity range. `email` is lowercased; `name` comes
/// from `email_contacts.name`. Messages with `internal_date_ts IS NULL`
/// are filtered out so the MIN/MAX is always non-null for emitted rows.
///
/// Used by the `PopulateCrmForUser` backfill step.
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_sent_message_recipient_contacts_by_link(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<Vec<CrmContactRange>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT
            LOWER(c.email_address)   AS "email!",
            c.name                   AS "name",
            MIN(m.internal_date_ts)  AS "first_at!",
            MAX(m.internal_date_ts)  AS "last_at!"
        FROM email_messages m
        JOIN email_message_recipients r ON r.message_id = m.id
        JOIN email_contacts c ON c.id = r.contact_id
        WHERE m.link_id = $1
          AND m.is_sent = true
          AND m.internal_date_ts IS NOT NULL
        GROUP BY LOWER(c.email_address), c.name
        "#,
        link_id,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| (r.email, r.name, r.first_at, r.last_at))
        .collect())
}

/// One row per external sender on received messages on `link_id`,
/// with the `(email, name, first_at, last_at)` shape — mirror of
/// [`fetch_sent_message_recipient_contacts_by_link`] for the received
/// direction. Drafts have `from_contact_id = NULL` so they're filtered
/// out automatically. `first_at` / `last_at` are MIN/MAX of
/// `internal_date_ts` over the contact's received messages.
///
/// Used by the `PopulateCrmForUser` backfill step to enumerate
/// external parties the link has received mail from so they can bump
/// `last_interaction` on already-tracked CRM companies (and create
/// contacts at those companies). Received-direction populates never
/// create new `crm_companies` rows — see
/// [`crm_core::companies_repo::CompaniesRepository::populate_contact`].
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_received_sender_contacts_by_link(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<Vec<CrmContactRange>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT
            LOWER(c.email_address)   AS "email!",
            c.name                   AS "name",
            MIN(m.internal_date_ts)  AS "first_at!",
            MAX(m.internal_date_ts)  AS "last_at!"
        FROM email_messages m
        JOIN email_contacts c ON c.id = m.from_contact_id
        WHERE m.link_id = $1
          AND m.is_sent = false
          AND m.from_contact_id IS NOT NULL
          AND m.internal_date_ts IS NOT NULL
        GROUP BY LOWER(c.email_address), c.name
        "#,
        link_id,
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| (r.email, r.name, r.first_at, r.last_at))
        .collect())
}

/// Returns true iff `link_id` still has at least one message that
/// touches `email` in either direction: a sent message whose
/// recipients (to/cc/bcc) include `email`, **or** a received message
/// whose `from_contact_id` matches `email`. Used by the
/// depopulate-CRM-contact backfill step as the pre-check — sources
/// now track interactions in both directions, so the source row must
/// stay until both directions are gone. `email` is matched
/// case-insensitively.
///
/// A message the provider no longer has (`provider_missing`: an Outlook
/// message deleted at the provider) doesn't count; it has left every
/// view, as a Gmail deletion removes the row.
#[tracing::instrument(skip(pool, email), err)]
pub async fn link_has_any_message_with(
    pool: &PgPool,
    link_id: Uuid,
    email: &str,
) -> Result<bool, sqlx::Error> {
    let normalized = email.to_ascii_lowercase();
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM email_messages m
            JOIN email_message_recipients r ON r.message_id = m.id
            JOIN email_contacts c ON c.id = r.contact_id
            WHERE m.link_id = $1
              AND m.is_sent = true
              AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
              AND c.link_id = $1
              AND LOWER(c.email_address) = $2
            UNION ALL
            SELECT 1
            FROM email_messages m
            JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.link_id = $1
              AND m.is_sent = false
              AND NOT COALESCE((m.mailbox_state->>'provider_missing')::boolean, false)
              AND c.link_id = $1
              AND LOWER(c.email_address) = $2
            LIMIT 1
        ) AS "exists!"
        "#,
        link_id,
        normalized,
    )
    .fetch_one(pool)
    .await
}

/// fetch recipients (to, cc, bcc) from db
#[tracing::instrument(skip(executor), err)]
pub async fn fetch_db_recipients<'e, E>(
    executor: E,
    message_db_id: Uuid,
) -> Result<Vec<(db::contact::Contact, db::address::EmailRecipientType)>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    // Fetch address and recipient type together
    sqlx::query_as!(
        RecipientQueryResult,
        r#"
        SELECT
            mr.message_id,
            c.id,
            c.link_id,
            c.email_address,
            COALESCE(mr.name, c.name) as "name", -- name from message overrides contact name
            c.original_photo_url,
            c.sfs_photo_url,
            c.created_at,
            c.updated_at,
            mr.recipient_type as "recipient_type!: db::address::EmailRecipientType"
        FROM email_message_recipients mr
        JOIN email_contacts c ON mr.contact_id = c.id
        WHERE mr.message_id = $1
        ORDER BY mr.recipient_type, mr.contact_id
        "#,
        message_db_id
    )
    .map(|row| {
        (
            db::contact::Contact {
                id: row.id,
                link_id: row.link_id,
                email_address: Some(row.email_address),
                name: row.name,
                original_photo_url: row.original_photo_url,
                sfs_photo_url: row.sfs_photo_url,
                created_at: row.created_at,
                updated_at: row.updated_at,
            },
            row.recipient_type,
        )
    })
    .fetch_all(executor)
    .await
}

/// Fetches all recipients for a given list of message IDs in a single query
#[tracing::instrument(skip(executor), err)]
pub async fn fetch_db_recipients_in_bulk<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<(db::contact::Contact, db::address::EmailRecipientType)>>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if message_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let results = sqlx::query_as!(
        RecipientQueryResult,
        r#"
        SELECT
            mr.message_id,
            c.id,
            c.link_id,
            c.email_address,
            COALESCE(mr.name, c.name) as "name", -- name from message overrides contact name
            c.original_photo_url,
            c.sfs_photo_url,
            c.created_at,
            c.updated_at,
            mr.recipient_type as "recipient_type!: db::address::EmailRecipientType"
        FROM email_messages m
        JOIN email_message_recipients mr ON m.id = mr.message_id
        JOIN email_contacts c ON mr.contact_id = c.id
        WHERE
            m.id = ANY($1)
        ORDER BY mr.message_id, mr.recipient_type, mr.contact_id
        "#,
        message_ids
    )
    .fetch_all(executor)
    .await?;

    let mut recipients_map = HashMap::new();
    for row in results {
        let email_address = db::contact::Contact {
            id: row.id,
            link_id: row.link_id,
            email_address: Some(row.email_address),
            original_photo_url: row.original_photo_url,
            sfs_photo_url: row.sfs_photo_url,
            name: row.name,
            created_at: row.created_at,
            updated_at: row.updated_at,
        };

        recipients_map
            .entry(row.message_id)
            .or_insert_with(Vec::new)
            .push((email_address, row.recipient_type));
    }

    Ok(recipients_map)
}

/// The distinct sender contacts of `message_ids`.
#[tracing::instrument(skip(executor), err)]
pub async fn fetch_sender_contacts_by_message_ids<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> Result<Vec<db::contact::Contact>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if message_ids.is_empty() {
        return Ok(Vec::new());
    }

    // Create a set of unique IDs to query
    let unique_ids: HashSet<Uuid> = message_ids.iter().cloned().collect();
    let unique_ids_vec: Vec<Uuid> = unique_ids.into_iter().collect();

    // Fetch all email addresses that exist
    sqlx::query_as!(
        db::contact::Contact,
        r#"
            SELECT
                c.id,
                c.link_id,
                c.email_address,
                COALESCE(m.from_name, c.name) as "name", -- name from message overrides contact name
                c.original_photo_url,
                c.sfs_photo_url,
                c.created_at,
                c.updated_at
            FROM email_messages m
            INNER JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.id = ANY($1)
            AND m.from_contact_id IS NOT NULL
        "#,
        &unique_ids_vec
    )
    .fetch_all(executor)
    .await
}

/// Fetches sender contacts for multiple messages and returns a map keyed by message_id
#[tracing::instrument(skip(executor), err)]
pub async fn fetch_senders_by_message_ids<'e, E>(
    executor: E,
    message_ids: &[Uuid],
) -> Result<HashMap<Uuid, db::contact::Contact>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    if message_ids.is_empty() {
        return Ok(HashMap::new());
    }

    // Temporary struct to capture message_id along with contact data
    struct SenderQueryResult {
        message_id: Uuid,
        id: Uuid,
        link_id: Uuid,
        email_address: Option<String>,
        name: Option<String>,
        original_photo_url: Option<String>,
        sfs_photo_url: Option<String>,
        created_at: chrono::DateTime<chrono::Utc>,
        updated_at: chrono::DateTime<chrono::Utc>,
    }

    let results = sqlx::query_as!(
        SenderQueryResult,
        r#"
            SELECT
                m.id as message_id,
                c.id,
                c.link_id,
                c.email_address,
                COALESCE(m.from_name, c.name) as "name",
                c.original_photo_url,
                c.sfs_photo_url,
                c.created_at,
                c.updated_at
            FROM email_messages m
            INNER JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE m.id = ANY($1)
            AND m.from_contact_id IS NOT NULL
        "#,
        message_ids
    )
    .fetch_all(executor)
    .await?;

    let mut senders_map = HashMap::new();
    for row in results {
        let contact = db::contact::Contact {
            id: row.id,
            link_id: row.link_id,
            email_address: row.email_address,
            name: row.name,
            original_photo_url: row.original_photo_url,
            sfs_photo_url: row.sfs_photo_url,
            created_at: row.created_at,
            updated_at: row.updated_at,
        };
        senders_map.insert(row.message_id, contact);
    }

    Ok(senders_map)
}

/// Fetches all unique sender contacts for given thread IDs, ordered by message creation time.
/// Returns a map of thread_id -> Vec<(email, name)>.
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_contacts_by_thread_ids(
    pool: &PgPool,
    thread_ids: &[Uuid],
) -> Result<ThreadContactsMap, sqlx::Error> {
    if thread_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = sqlx::query_as!(
        ThreadSender,
        r#"
        SELECT
            m.thread_id,
            c.email_address as "email_address!",
            COALESCE(m.from_name, c.name) as "name"
        FROM email_messages m
        JOIN email_contacts c ON m.from_contact_id = c.id
        WHERE m.thread_id = ANY($1) AND m.from_contact_id IS NOT NULL
        ORDER BY m.created_at ASC
        "#,
        thread_ids
    )
    .fetch_all(pool)
    .await?;

    Ok(reads::group_thread_senders(rows))
}

/// returns all email addresses and names the passed link has sent emails to.
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_contacts_by_link_id(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<Vec<address::ContactInfoWithInteraction>, sqlx::Error> {
    // Execute the query directly returning service::Contact objects
    let db_contacts = sqlx::query_as!(
        db::contact::ContactWithInteraction,
        r#"
        WITH
            -- Get all individual interactions with timestamps
            LinkMessageTimestamps AS (
                SELECT
                    m.link_id,
                    mr.contact_id AS contact_address_id,
                    m.internal_date_ts
                FROM
                    email_messages m
                JOIN
                    email_message_recipients mr ON m.id = mr.message_id
                WHERE
                    m.link_id = $1
                    AND m.is_sent = TRUE
                    AND mr.contact_id IS NOT NULL
            ),
            -- Get the latest interaction timestamp for each contact_address_id
            LatestContactInteractions AS (
                SELECT
                    lmt.link_id,
                    lmt.contact_address_id,
                    MAX(lmt.internal_date_ts) AS last_interaction_ts
                FROM
                    LinkMessageTimestamps lmt
                WHERE
                    lmt.contact_address_id IS NOT NULL
                GROUP BY
                    lmt.link_id,
                    lmt.contact_address_id
            )
        -- Final SELECT to join with email_addresses and get details
        SELECT
            c.email_address as "email_address!",
            c.name as "name?",
            c.sfs_photo_url as "photo_url?",
            lci.last_interaction_ts as "last_interaction!"
        FROM
            LatestContactInteractions lci
        JOIN
            email_contacts c ON lci.contact_address_id = c.id
        ORDER BY
            lci.last_interaction_ts DESC, c.email_address
        "#,
        link_id
    )
    .fetch_all(pool)
    .await?;

    Ok(db_contacts.into_iter().map(Into::into).collect())
}

/// Every distinct non-generic address the link has sent mail to, lowercased
/// and as written (a plus-tagged address is its own contact). Messages in spam
/// or trash now are left out: Gmail's by their SPAM or TRASH label, Outlook's
/// and IMAP's by their mailbox state.
///
/// It reads the whole mailbox's sent mail once per backfill, about a second
/// for 60k sent messages with a warm cache. The timeout leaves room for a
/// cold cache under stale statistics, where the label probes are random reads,
/// while still stopping a runaway read.
#[tracing::instrument(skip(pool), err)]
pub async fn fetch_contacts_emails_by_link_id(
    pool: &PgPool,
    link_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '600s'")
        .execute(&mut *tx)
        .await?;

    let is_gmail = sqlx::query_scalar!(
        r#"SELECT provider = 'GMAIL' AS "is_gmail!" FROM email_links WHERE id = $1"#,
        link_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(false);

    // Each provider keeps spam and trash in one place, so each reads only
    // that. Gmail's labels are probed through their index, which keeps the
    // sent messages an index-only read; Outlook and IMAP need each message's
    // mailbox state. A single query reading both would fetch every Gmail
    // message's row, which made a cold read several times slower.
    let emails = if is_gmail {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT
                c.email_address as "email_address!"
            FROM
                email_messages m
            JOIN
                email_message_recipients mr ON m.id = mr.message_id
            JOIN
                email_contacts c ON mr.contact_id = c.id
            WHERE
                m.link_id = $1
                AND m.is_sent = TRUE
                AND NOT EXISTS (
                    SELECT 1
                    FROM email_message_labels ml
                    WHERE ml.message_id = m.id
                      AND ml.label_id = ANY (ARRAY(
                          SELECT l.id
                          FROM email_labels l
                          WHERE l.link_id = $1
                            AND l.provider_label_id IN ('SPAM', 'TRASH')
                      ))
                )
            "#,
            link_id
        )
        .fetch_all(&mut *tx)
        .await?
    } else {
        sqlx::query_scalar!(
            r#"
            SELECT DISTINCT
                c.email_address as "email_address!"
            FROM
                email_messages m
            JOIN
                email_message_recipients mr ON m.id = mr.message_id
            JOIN
                email_contacts c ON mr.contact_id = c.id
            WHERE
                m.link_id = $1
                AND m.is_sent = TRUE
                AND NOT COALESCE(
                    m.mailbox_state @> '{"in_trash": true}'
                        OR m.mailbox_state @> '{"in_junk": true}',
                    false
                )
            "#,
            link_id
        )
        .fetch_all(&mut *tx)
        .await?
    };
    tx.commit().await?;

    Ok(reads::sent_contact_emails(emails))
}

/// Fetches non-null display names from `email_contacts` for `link_ids` and
/// `emails`, matched case-insensitively through `idx_email_contacts_link_id_lower_email`.
#[tracing::instrument(
    skip_all,
    fields(
        links = link_ids.len(),
        emails = emails.len(),
        rows = tracing::field::Empty,
    ),
    err
)]
pub async fn fetch_contact_names_by_link_ids_and_emails(
    pool: &PgPool,
    link_ids: &[Uuid],
    emails: &[String],
) -> Result<Vec<ContactDisplayNameRow>, sqlx::Error> {
    let Some((unique_links, lower_emails)) = reads::contact_name_lookup_keys(link_ids, emails)
    else {
        return Ok(Vec::new());
    };

    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '3s'")
        .execute(&mut *tx)
        .await?;
    let rows = sqlx::query_as!(
        ContactDisplayNameRow,
        r#"
        WITH pairs AS MATERIALIZED (
            SELECT l.link_id, e.email
            FROM UNNEST($1::uuid[]) AS l(link_id)
            CROSS JOIN UNNEST($2::text[]) AS e(email)
        )
        SELECT
            c.link_id AS "link_id!",
            LOWER(c.email_address) AS "email!",
            COALESCE(c.name, '') AS "name!"
        FROM pairs p
        CROSS JOIN LATERAL (
            SELECT c.link_id, c.email_address, c.name, c.updated_at, c.id
            FROM email_contacts c
            WHERE c.link_id = p.link_id
              AND LOWER(c.email_address) = p.email
              AND COALESCE(c.name, '') <> ''
            OFFSET 0
        ) c
        ORDER BY c.updated_at DESC, c.id DESC
        "#,
        &unique_links,
        &lower_emails,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    tracing::Span::current().record("rows", rows.len());
    Ok(rows)
}
