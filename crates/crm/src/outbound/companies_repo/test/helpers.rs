use crate::domain::email_policy_api::EmailPolicyActor;
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) async fn seed_team(pool: &PgPool, team_id: Uuid, owner_id: &str) -> sqlx::Result<()> {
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

pub(super) async fn insert_company(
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

pub(super) async fn insert_email_link(
    pool: &PgPool,
    owner_id: &str,
    email: &str,
) -> sqlx::Result<Uuid> {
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

pub(super) async fn consent_to_mailbox(
    pool: &PgPool,
    team: Uuid,
    link: Uuid,
) -> anyhow::Result<()> {
    use crate::domain::email_privacy::{EmailPrivacyChange, EmailPrivacyRepository};
    let user = sqlx::query_scalar!("SELECT macro_id FROM email_links WHERE id = $1", link)
        .fetch_one(pool)
        .await?;
    sqlx::query!("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member') ON CONFLICT DO NOTHING", team, user).execute(pool).await?;
    super::super::CompaniesRepositoryImpl::new(pool.clone())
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
pub(super) async fn insert_interaction(
    pool: &PgPool,
    link: Uuid,
    email: &str,
    at: chrono::DateTime<chrono::Utc>,
    sent: bool,
) -> anyhow::Result<Uuid> {
    let thread = Uuid::now_v7();
    let message = Uuid::now_v7();
    let contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread,
        link
    )
    .execute(pool)
    .await?;
    let contact = sqlx::query_scalar!(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)
           ON CONFLICT (link_id, email_address) DO UPDATE SET email_address = EXCLUDED.email_address RETURNING id"#, contact, link, email
    ).fetch_one(pool).await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, internal_date_ts, is_sent, is_draft)
           VALUES ($1, $2, $3, $4, $5, $6, FALSE)"#, message, thread, link, if sent { None } else { Some(contact) }, at, sent
    ).execute(pool).await?;
    if sent {
        sqlx::query!("INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')", message, contact).execute(pool).await?;
    }
    Ok(thread)
}

pub(super) async fn insert_contact_with_source(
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

pub(super) async fn count_contacts(pool: &PgPool, company_id: Uuid) -> sqlx::Result<i64> {
    let (count,): (i64,) =
        sqlx::query_as(r#"SELECT COUNT(*) FROM crm_contacts WHERE company_id = $1"#)
            .bind(company_id)
            .fetch_one(pool)
            .await?;
    Ok(count)
}

pub(super) async fn count_sources_for_company(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<i64> {
    let (count,): (i64,) = sqlx::query_as(
        r#"SELECT COUNT(*) FROM crm_contact_sources cs
           JOIN crm_contacts ct ON ct.id = cs.contact_id
           WHERE ct.company_id = $1"#,
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub(super) async fn fetch_email_sync(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<Option<bool>> {
    let row: Option<(bool,)> =
        sqlx::query_as(r#"SELECT email_sync FROM crm_companies WHERE id = $1"#)
            .bind(company_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(s,)| s))
}

pub(super) async fn fetch_company_custom_name(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<Option<Option<String>>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as(r#"SELECT custom_name FROM crm_companies WHERE id = $1"#)
            .bind(company_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(n,)| n))
}

pub(super) async fn fetch_contact_name(
    pool: &PgPool,
    contact_id: Uuid,
) -> sqlx::Result<Option<Option<String>>> {
    let row: Option<(Option<String>,)> =
        sqlx::query_as(r#"SELECT name FROM crm_contacts WHERE id = $1"#)
            .bind(contact_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(n,)| n))
}

pub(super) async fn fetch_company_hidden(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<Option<bool>> {
    let row: Option<(bool,)> = sqlx::query_as(r#"SELECT hidden FROM crm_companies WHERE id = $1"#)
        .bind(company_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(h,)| h))
}

pub(super) async fn fetch_contact_hidden(
    pool: &PgPool,
    contact_id: Uuid,
) -> sqlx::Result<Option<bool>> {
    let row: Option<(bool,)> = sqlx::query_as(r#"SELECT hidden FROM crm_contacts WHERE id = $1"#)
        .bind(contact_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(h,)| h))
}

pub(super) async fn fetch_company_updated_at(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<Option<chrono::DateTime<chrono::Utc>>> {
    let row: Option<(chrono::DateTime<chrono::Utc>,)> =
        sqlx::query_as(r#"SELECT updated_at FROM crm_companies WHERE id = $1"#)
            .bind(company_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(updated_at,)| updated_at))
}

pub(super) async fn fetch_contact_updated_at(
    pool: &PgPool,
    contact_id: Uuid,
) -> sqlx::Result<Option<chrono::DateTime<chrono::Utc>>> {
    let row: Option<(chrono::DateTime<chrono::Utc>,)> =
        sqlx::query_as(r#"SELECT updated_at FROM crm_contacts WHERE id = $1"#)
            .bind(contact_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(updated_at,)| updated_at))
}

pub(super) async fn fetch_company_interactions(
    pool: &PgPool,
    company_id: Uuid,
) -> sqlx::Result<Option<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)>> {
    sqlx::query_as(r#"SELECT first_interaction, last_interaction FROM crm_companies WHERE id = $1"#)
        .bind(company_id)
        .fetch_optional(pool)
        .await
}

pub(super) async fn fetch_contact_interactions(
    pool: &PgPool,
    contact_id: Uuid,
) -> sqlx::Result<Option<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)>> {
    sqlx::query_as(r#"SELECT first_interaction, last_interaction FROM crm_contacts WHERE id = $1"#)
        .bind(contact_id)
        .fetch_optional(pool)
        .await
}

pub(super) async fn fetch_company_for_domain(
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

pub(super) async fn fetch_contact_id(
    pool: &PgPool,
    company_id: Uuid,
    email: &str,
) -> sqlx::Result<Option<Uuid>> {
    let row: Option<(Uuid,)> = sqlx::query_as(
        r#"SELECT id FROM crm_contacts WHERE company_id = $1 AND LOWER(email) = LOWER($2) LIMIT 1"#,
    )
    .bind(company_id)
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| id))
}

pub(super) async fn enable_crm_for_team(pool: &PgPool, team_id: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        r#"INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, TRUE)
           ON CONFLICT (team_id) DO NOTHING"#,
    )
    .bind(team_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn count_companies_for_domain(
    pool: &PgPool,
    team_id: Uuid,
    domain: &str,
) -> sqlx::Result<i64> {
    let (count,): (i64,) = sqlx::query_as(
        r#"SELECT COUNT(*) FROM crm_companies c
           JOIN crm_domains d ON d.company_id = c.id
           WHERE c.team_id = $1 AND LOWER(d.domain) = LOWER($2)"#,
    )
    .bind(team_id)
    .bind(domain)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

/// Inserts a bare contact under `company_id` (no source row needed for the
/// comment tests).
pub(super) async fn insert_contact(
    pool: &PgPool,
    company_id: Uuid,
    email: &str,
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
    Ok(contact_id)
}

/// Records that `retired_id` was merged into `survivor_id`.
pub(crate) async fn insert_company_alias(pool: &PgPool, retired_id: Uuid, survivor_id: Uuid) {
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
pub(crate) async fn insert_contact_alias(pool: &PgPool, retired_id: Uuid, survivor_id: Uuid) {
    let merge_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO crm_merges (
            id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
        )
        SELECT $1, team_id, 'macro|admin@example.com', 'contact', $2, 'fingerprint', $3, ARRAY[$4::uuid], '{}'
        FROM crm_contacts WHERE id = $3
        "#,
        merge_id,
        Uuid::now_v7(),
        survivor_id,
        retired_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id) VALUES ($1, $2, $3)",
        retired_id,
        survivor_id,
        merge_id,
    )
    .execute(pool)
    .await
    .unwrap();
}
