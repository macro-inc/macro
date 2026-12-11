//! `email_threads.hidden_reason` on Macro's sign-in mail
//! (`20261210235103_email_thread_hidden_reason.sql`): every write that puts
//! a sign-in address on a thread flags it, the backfill flags the threads
//! written before the triggers, and Team lists leave flagged threads out.
//! Threads are the `email_crm_sign_in` fixture's, named by their provider id
//! less its `kappa:` prefix.

use super::*;
use email_types::sign_in_email::SIGN_IN_SENDERS;

const OLGA_LINK: &str = "00000000-0000-4000-8000-000000000211";
const ARI_LINK: &str = "00000000-0000-4000-8000-000000000212";
const MIA_LINK: &str = "00000000-0000-4000-8000-000000000213";
const OLGA: &str = "olga@kappa.example.com";

const BACKFILL: &str = include_str!(
    "../../../../../../../macro_db/macro_db_client/migrations/20261210235106_flag_existing_sign_in_threads.sql"
);

/// The fixture's threads that hold sign-in mail: from the sign-in sender,
/// from the dev sign-in sender in mixed case, and a reply that names the
/// sign-in sender only as its recipient.
const SIGN_IN_THREADS: [&str; 4] = ["mia_sign_in", "outlook_sign_in", "sign_in", "sign_in_reply"];

async fn flagged(pool: &Pool<Postgres>) -> anyhow::Result<Vec<String>> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT substr(provider_id, 7) FROM email_threads
         WHERE provider_id LIKE 'kappa:%' AND hidden_reason = 'macro_sign_in'
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await?)
}

async fn thread_id(pool: &Pool<Postgres>, name: &str) -> anyhow::Result<Uuid> {
    Ok(
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM email_threads WHERE provider_id = $1")
            .bind(format!("kappa:{name}"))
            .fetch_one(pool)
            .await?,
    )
}

/// Olga's contact for `address`, made if her inbox has none.
async fn contact_in_olgas_inbox(pool: &Pool<Postgres>, address: &str) -> anyhow::Result<Uuid> {
    Ok(sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO email_contacts (id, link_id, email_address)
         VALUES (md5($1 || $2)::uuid, $1::uuid, $2)
         ON CONFLICT (link_id, email_address) DO UPDATE SET email_address = EXCLUDED.email_address
         RETURNING id",
    )
    .bind(OLGA_LINK)
    .bind(address)
    .fetch_one(pool)
    .await?)
}

/// A new message in Olga's `thread` from `from`, without recipients.
async fn add_message(
    pool: &Pool<Postgres>,
    thread: Uuid,
    name: &str,
    from: Uuid,
) -> anyhow::Result<Uuid> {
    Ok(sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject,
                                     is_sent, is_draft, internal_date_ts, global_id)
         VALUES (md5('kappa-message' || $1)::uuid, $2, $3::uuid, 'kappa-m:' || $1, $4, $1,
                 FALSE, FALSE, '2026-02-01', '<' || $1 || '@later.kappa.example.com>')
         RETURNING id",
    )
    .bind(name)
    .bind(thread)
    .bind(OLGA_LINK)
    .bind(from)
    .fetch_one(pool)
    .await?)
}

/// What the owner, the admin and the plain member list on Macro's domain.
async fn listed_on_macro(pool: &Pool<Postgres>) -> anyhow::Result<[Vec<String>; 3]> {
    let macro_com = company(&["macro.com"]);
    Ok([
        super::hidden::listed(pool, OLGA_LINK, "macro|olga@kappa.example.com", &macro_com).await?,
        super::hidden::listed(pool, ARI_LINK, "macro|ari@kappa.example.com", &macro_com).await?,
        super::hidden::listed(pool, MIA_LINK, "macro|mia@kappa.example.com", &macro_com).await?,
    ])
}

/// Writing sign-in mail flags its thread, whatever the address's case and
/// whether it sends the mail or only receives it, and other mail from
/// Macro's domain stays unflagged. When this fails a CRM read lists or
/// opens a sign-in code.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn writing_sign_in_mail_flags_its_thread(pool: Pool<Postgres>) -> anyhow::Result<()> {
    assert_eq!(flagged(&pool).await?, SIGN_IN_THREADS);
    Ok(())
}

/// A sign-in message that lands in a thread that held none flags it, as
/// its sender or only as a recipient, and the thread leaves every Team list.
/// When this fails a code arriving in an existing conversation is listed.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn a_sign_in_message_flags_a_thread_that_held_none(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let news = thread_id(&pool, "macro_news").await?;
    let sign_in = contact_in_olgas_inbox(&pool, &SIGN_IN_SENDERS[1].to_uppercase()).await?;
    add_message(&pool, news, "news_code", sign_in).await?;
    assert_eq!(
        flagged(&pool).await?,
        [
            "macro_news",
            "mia_sign_in",
            "outlook_sign_in",
            "sign_in",
            "sign_in_reply"
        ]
    );
    assert_eq!(
        listed_on_macro(&pool).await?,
        [Vec::<String>::new(), vec![], vec![]]
    );

    let other: String = sqlx::query_scalar(
        "SELECT substr(provider_id, 7) FROM email_threads
         WHERE link_id = $1::uuid AND provider_id LIKE 'kappa:%' AND hidden_reason IS NULL
         ORDER BY provider_id LIMIT 1",
    )
    .bind(OLGA_LINK)
    .fetch_one(&pool)
    .await?;
    let olga = contact_in_olgas_inbox(&pool, OLGA).await?;
    let message = add_message(&pool, thread_id(&pool, &other).await?, "to_sign_in", olga).await?;
    assert!(!flagged(&pool).await?.contains(&other));
    sqlx::query(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
         VALUES ($1, $2, 'CC')",
    )
    .bind(message)
    .bind(contact_in_olgas_inbox(&pool, SIGN_IN_SENDERS[2]).await?)
    .execute(&pool)
    .await?;
    assert!(flagged(&pool).await?.contains(&other));
    Ok(())
}

/// A message moved into another thread flags that thread when it names a
/// sign-in address, here only as a recipient. When this fails a provider
/// regrouping a conversation carries a code into a listed thread.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn moving_sign_in_mail_flags_the_thread_it_joins(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let news = thread_id(&pool, "macro_news").await?;
    sqlx::query("UPDATE email_messages SET thread_id = $1 WHERE id = md5('kappa-message' || 'sign_in_reply')::uuid")
        .bind(news)
        .execute(&pool)
        .await?;
    assert!(flagged(&pool).await?.contains(&"macro_news".to_owned()));
    Ok(())
}

/// Rewriting a message with its own sender, as sync's upsert does when any
/// column changes, leaves its thread unflagged, and a sender that changes to
/// a sign-in address flags it. When this fails a re-synced message whose
/// sender became a sign-in address stays listed.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn a_sender_changed_to_a_sign_in_address_flags_its_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let news_message = "md5('kappa-message' || 'macro_news')::uuid";
    sqlx::query(&format!(
        "UPDATE email_messages SET from_contact_id = from_contact_id, is_read = TRUE WHERE id = {news_message}"
    ))
    .execute(&pool)
    .await?;
    assert_eq!(flagged(&pool).await?, SIGN_IN_THREADS);

    let sign_in = contact_in_olgas_inbox(&pool, SIGN_IN_SENDERS[3]).await?;
    sqlx::query(&format!(
        "UPDATE email_messages SET from_contact_id = $1 WHERE id = {news_message}"
    ))
    .bind(sign_in)
    .execute(&pool)
    .await?;
    assert!(flagged(&pool).await?.contains(&"macro_news".to_owned()));
    Ok(())
}

/// The backfill flags the threads that held sign-in mail before the
/// triggers existed, and no other. When this fails mail that arrived before
/// the deploy still lists.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn the_backfill_flags_threads_written_before_the_triggers(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query("UPDATE email_threads SET hidden_reason = NULL")
        .execute(&pool)
        .await?;
    assert!(flagged(&pool).await?.is_empty());
    sqlx::raw_sql(BACKFILL).execute(&pool).await?;
    assert_eq!(flagged(&pool).await?, SIGN_IN_THREADS);
    Ok(())
}

/// The database's sign-in addresses are exactly `SIGN_IN_SENDERS`, in any
/// case. When this fails one side learned a sender the other misses.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_database_knows_every_sign_in_sender(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let definition: String = sqlx::query_scalar(
        "SELECT pg_get_functiondef('email_is_macro_sign_in_address(text)'::regprocedure)",
    )
    .fetch_one(&pool)
    .await?;
    let literals: Vec<&str> = definition
        .split('\'')
        .skip(1)
        .step_by(2)
        .filter(|literal| *literal != "@")
        .collect();
    let mut listed: Vec<String> = literals.chunks(2).map(|sender| sender.join("@")).collect();
    listed.sort_unstable();
    let mut senders: Vec<String> = SIGN_IN_SENDERS.map(str::to_owned).to_vec();
    senders.sort_unstable();
    assert_eq!(listed, senders);
    for sender in SIGN_IN_SENDERS {
        for address in [sender.to_owned(), sender.to_uppercase()] {
            let matched: bool = sqlx::query_scalar("SELECT email_is_macro_sign_in_address($1)")
                .bind(&address)
                .fetch_one(&pool)
                .await?;
            assert!(matched, "{address}");
        }
    }
    let other: bool = sqlx::query_scalar("SELECT email_is_macro_sign_in_address($1)")
        .bind(format!("{}.example.com", SIGN_IN_SENDERS[0]))
        .fetch_one(&pool)
        .await?;
    assert!(!other);
    Ok(())
}
