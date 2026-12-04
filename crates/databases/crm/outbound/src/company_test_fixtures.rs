//! Shared Postgres fixtures for repository and CRM HTTP tests.
//! Runtime SQL lets the test-utils feature compile with SQLx offline.

use crate::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use crm_core::{companies_repo::CompaniesRepository, email_policy_api::EmailPolicyActor};
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";

/// Insert the team and its owner records.
pub async fn seed_team(pool: &PgPool, team_id: Uuid, owner_id: &str) -> sqlx::Result<()> {
    let macro_user_id = Uuid::now_v7();

    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)"#,
    )
    .bind(macro_user_id)
    .bind(owner_id)
    .bind(owner_id)
    .bind(format!("stripe_{macro_user_id}"))
    .execute(pool)
    .await?;

    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#)
        .bind(owner_id)
        .bind(owner_id)
        .bind(macro_user_id)
        .execute(pool)
        .await?;

    sqlx::query(r#"INSERT INTO team (id, name, owner_id) VALUES ($1, $2, $3)"#)
        .bind(team_id)
        .bind("test team")
        .bind(owner_id)
        .execute(pool)
        .await?;

    Ok(())
}

/// Insert a company and its known domains.
pub async fn insert_company(
    pool: &PgPool,
    team_id: Uuid,
    email_sync: bool,
    domains: &[&str],
) -> sqlx::Result<Uuid> {
    let company_id = Uuid::now_v7();

    sqlx::query(
        r#"INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction)
           VALUES ($1, $2, $3, now(), now())"#,
    )
    .bind(company_id)
    .bind(team_id)
    .bind(email_sync)
    .execute(pool)
    .await?;

    for domain in domains {
        sqlx::query(r#"INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)"#)
            .bind(company_id)
            .bind(team_id)
            .bind(*domain)
            .execute(pool)
            .await?;
    }

    Ok(company_id)
}

/// Connect a test user’s mailbox.
pub async fn insert_email_link(pool: &PgPool, owner_id: &str, email: &str) -> sqlx::Result<Uuid> {
    let link_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $3, $4, 'GMAIL')"#,
    )
    .bind(link_id)
    .bind(owner_id)
    .bind(format!("fa_{link_id}"))
    .bind(email)
    .execute(pool)
    .await?;
    Ok(link_id)
}

/// Record a team sharing grant for a mailbox.
pub async fn consent_to_mailbox(pool: &PgPool, team: Uuid, link: Uuid) -> anyhow::Result<()> {
    use crm_core::email_privacy::{EmailPrivacyChange, EmailPrivacyRepository};
    let user = sqlx::query_scalar::<_, String>("SELECT macro_id FROM email_links WHERE id = $1")
        .bind(link)
        .fetch_one(pool)
        .await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member') ON CONFLICT DO NOTHING",
    )
    .bind(team)
    .bind(&user)
    .execute(pool)
    .await?;
    CompaniesRepositoryImpl::new(pool.clone())
        .change_email_privacy(
            team,
            &user,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::SetConsent {
                enabled: true,
                link_id: Some(link),
            },
        )
        .await?;
    Ok(())
}

/// Persist a real non-draft interaction before delivering its CRM job.
pub async fn insert_interaction(
    pool: &PgPool,
    link: Uuid,
    email: &str,
    at: chrono::DateTime<chrono::Utc>,
    sent: bool,
) -> anyhow::Result<Uuid> {
    let thread = Uuid::now_v7();
    let message = Uuid::now_v7();
    let contact = Uuid::now_v7();
    sqlx::query("INSERT INTO email_threads (id, link_id) VALUES ($1, $2)")
        .bind(thread)
        .bind(link)
        .execute(pool)
        .await?;
    let contact = sqlx::query_scalar::<_, Uuid>(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)
           ON CONFLICT (link_id, email_address) DO UPDATE SET email_address = EXCLUDED.email_address RETURNING id"#,
    )
    .bind(contact)
    .bind(link)
    .bind(email)
    .fetch_one(pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, internal_date_ts, is_sent, is_draft)
           VALUES ($1, $2, $3, $4, $5, $6, FALSE)"#,
    )
    .bind(message)
    .bind(thread)
    .bind(link)
    .bind((!sent).then_some(contact))
    .bind(at)
    .bind(sent)
    .execute(pool)
    .await?;
    if sent {
        sqlx::query(
            "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        )
        .bind(message)
        .bind(contact)
        .execute(pool)
        .await?;
    }
    Ok(thread)
}

/// Insert a contact supplied by the given email source.
pub async fn insert_contact_with_source(
    pool: &PgPool,
    company_id: Uuid,
    email: &str,
    link_id: Uuid,
) -> sqlx::Result<Uuid> {
    let contact_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction)
           VALUES ($1, $2, $3, now(), now())"#,
    )
    .bind(contact_id)
    .bind(company_id)
    .bind(email)
    .execute(pool)
    .await?;
    sqlx::query(r#"INSERT INTO crm_contact_sources (contact_id, link_id) VALUES ($1, $2)"#)
        .bind(contact_id)
        .bind(link_id)
        .execute(pool)
        .await?;
    Ok(contact_id)
}

/// Count contacts under the company.
pub async fn count_contacts(pool: &PgPool, company_id: Uuid) -> sqlx::Result<i64> {
    let (count,): (i64,) =
        sqlx::query_as(r#"SELECT COUNT(*) FROM crm_contacts WHERE company_id = $1"#)
            .bind(company_id)
            .fetch_one(pool)
            .await?;
    Ok(count)
}

/// Read whether the company enables inbound email capture.
pub async fn fetch_email_sync(pool: &PgPool, company_id: Uuid) -> sqlx::Result<Option<bool>> {
    let row: Option<(bool,)> =
        sqlx::query_as(r#"SELECT email_sync FROM crm_companies WHERE id = $1"#)
            .bind(company_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(s,)| s))
}

/// Read whether the company is hidden.
pub async fn fetch_company_hidden(pool: &PgPool, company_id: Uuid) -> sqlx::Result<Option<bool>> {
    let row: Option<(bool,)> = sqlx::query_as(r#"SELECT hidden FROM crm_companies WHERE id = $1"#)
        .bind(company_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(h,)| h))
}

/// Find a company by its team and domain.
pub async fn fetch_company_for_domain(
    pool: &PgPool,
    team_id: Uuid,
    domain: &str,
) -> sqlx::Result<Option<Uuid>> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        r#"SELECT c.id
           FROM crm_companies c
           JOIN crm_domains d ON d.company_id = c.id
           WHERE c.team_id = $1 AND LOWER(d.domain) = LOWER($2)
           LIMIT 1"#,
    )
    .bind(team_id)
    .bind(domain)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| id))
}

/// Inserts a bare contact under `company_id` (no source row needed for the
/// comment tests).
pub async fn insert_contact(pool: &PgPool, company_id: Uuid, email: &str) -> sqlx::Result<Uuid> {
    let contact_id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction)
           VALUES ($1, $2, $3, now(), now())"#,
    )
    .bind(contact_id)
    .bind(company_id)
    .bind(email)
    .execute(pool)
    .await?;
    Ok(contact_id)
}

/// Records that `retired_id` was merged into `survivor_id`.
pub async fn insert_company_alias(pool: &PgPool, retired_id: Uuid, survivor_id: Uuid) {
    let merge_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO crm_merges (
            id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
        )
        SELECT $1, team_id, 'macro|admin@example.com', 'company', $2, 'fingerprint', $3, ARRAY[$4]::uuid[], '{}'
        FROM crm_companies WHERE id = $3
        "#,
    )
    .bind(merge_id)
    .bind(Uuid::now_v7())
    .bind(survivor_id)
    .bind(retired_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
    )
    .bind(retired_id)
    .bind(survivor_id)
    .bind(merge_id)
    .execute(pool)
    .await
    .unwrap();
}

/// Records that `retired_id` was merged into the contact `survivor_id`.
pub async fn insert_contact_alias(pool: &PgPool, retired_id: Uuid, survivor_id: Uuid) {
    let merge_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO crm_merges (
            id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
        )
        SELECT $1, team_id, 'macro|admin@example.com', 'contact', $2, 'fingerprint', $3, ARRAY[$4::uuid], '{}'
        FROM crm_contacts WHERE id = $3
        "#,
    )
    .bind(merge_id)
    .bind(Uuid::now_v7())
    .bind(survivor_id)
    .bind(retired_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id) VALUES ($1, $2, $3)",
    )
    .bind(retired_id)
    .bind(survivor_id)
    .bind(merge_id)
    .execute(pool)
    .await
    .unwrap();
}

/// Insert an optionally named contact under the company.
pub async fn insert_named(
    pool: &PgPool,
    company_id: Uuid,
    email: Option<&str>,
    name: Option<&str>,
) -> anyhow::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction)
           VALUES ($1, $2, $3, $4, now(), now())"#,
    )
    .bind(id)
    .bind(company_id)
    .bind(email)
    .bind(name)
    .execute(pool)
    .await?;
    Ok(id)
}

async fn hide_contact(pool: &PgPool, id: Uuid) -> anyhow::Result<()> {
    sqlx::query(r#"UPDATE crm_contacts SET hidden = TRUE WHERE id = $1"#)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// A company whose contacts cover every ordering case: names and emails
/// that tie once lowercased, a name-only contact, two contacts with
/// neither (they sort last), and hidden contacts among them.
pub async fn seed_company(pool: &PgPool) -> anyhow::Result<(Uuid, Uuid, Vec<Uuid>)> {
    let team_id = Uuid::now_v7();
    seed_team(pool, team_id, "macro|owner@owner.test").await?;
    let company_id = insert_company(pool, team_id, true, &["acme.test"]).await?;
    let mut hidden = Vec::new();
    insert_named(pool, company_id, Some("zoe@acme.test"), Some("Zoe Adams")).await?;
    insert_named(pool, company_id, Some("anna@acme.test"), Some("anna smith")).await?;
    insert_named(
        pool,
        company_id,
        Some("anna2@acme.test"),
        Some("Anna Smith"),
    )
    .await?;
    insert_named(
        pool,
        company_id,
        Some("anna3@acme.test"),
        Some("ANNA SMITH"),
    )
    .await?;
    insert_named(pool, company_id, Some("mike@acme.test"), None).await?;
    insert_named(pool, company_id, None, Some("Nobody Mailed")).await?;
    insert_named(pool, company_id, None, None).await?;
    insert_named(pool, company_id, None, None).await?;
    hidden.push(insert_named(pool, company_id, Some("bob@acme.test"), Some("Bob")).await?);
    hidden.push(
        insert_named(
            pool,
            company_id,
            Some("anna4@acme.test"),
            Some("anna smith"),
        )
        .await?,
    );
    hidden.push(insert_named(pool, company_id, None, None).await?);
    for id in &hidden {
        hide_contact(pool, *id).await?;
    }
    Ok((team_id, company_id, hidden))
}

/// Seed a team member and their linked mailbox for policy tests.
pub async fn seed_email_policy(
    pool: &PgPool,
) -> anyhow::Result<(Uuid, Uuid, CompaniesRepositoryImpl)> {
    let team = Uuid::now_v7();
    seed_team(pool, team, OWNER).await?;
    let link = insert_email_link(pool, OWNER, "owner@example.com").await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')")
        .bind(team)
        .bind(OWNER)
        .execute(pool)
        .await?;
    Ok((team, link, CompaniesRepositoryImpl::new(pool.clone())))
}

/// Seed a team owner and their linked mailbox for privacy tests.
pub async fn seed_email_privacy(
    pool: &PgPool,
) -> anyhow::Result<(CompaniesRepositoryImpl, Uuid, Uuid)> {
    let team = Uuid::now_v7();
    seed_team(pool, team, OWNER).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')")
        .bind(team)
        .bind(OWNER)
        .execute(pool)
        .await?;
    let link = insert_email_link(pool, OWNER, "owner@example.com").await?;
    Ok((CompaniesRepositoryImpl::new(pool.clone()), team, link))
}

/// Read whether email privacy admits the thread.
pub async fn email_thread_allowed(pool: &PgPool, team: Uuid, thread: Uuid) -> anyhow::Result<bool> {
    Ok(
        sqlx::query_scalar(r#"SELECT crm_email_thread_allowed($1, $2) AS "allowed!""#)
            .bind(team)
            .bind(thread)
            .fetch_one(pool)
            .await?,
    )
}

/// Populate a contact through the email ingestion path.
pub async fn deliver_contact(
    repo: &CompaniesRepositoryImpl,
    team: Uuid,
    link: Uuid,
    email: &str,
) -> anyhow::Result<()> {
    repo.populate_contact(
        &team,
        &link,
        email.split('@').nth(1).unwrap(),
        email,
        None,
        Utc::now(),
        Utc::now(),
        true,
    )
    .await?;
    Ok(())
}
