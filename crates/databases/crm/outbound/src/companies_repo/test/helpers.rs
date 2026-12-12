use sqlx::PgPool;
use uuid::Uuid;

pub(crate) use crate::company_test_fixtures::{
    consent_to_mailbox, count_contacts, fetch_company_for_domain, fetch_company_hidden,
    fetch_email_sync, insert_company, insert_company_alias, insert_contact, insert_contact_alias,
    insert_contact_with_source, insert_email_link, insert_interaction, seed_team,
};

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

/// Run the CRM Trash purge as the deleted-item poller does, over the real
/// databases write path, as of `now`.
#[cfg(feature = "trash_purge")]
pub(crate) async fn purge_trash(
    pool: &PgPool,
    now: chrono::DateTime<chrono::Utc>,
) -> crate::crm_trash::PurgeReport {
    purge_trash_until(
        pool,
        now,
        std::time::Instant::now() + std::time::Duration::from_secs(600),
    )
    .await
}

/// Run the CRM Trash purge as of `now`, starting no removal after `stop_at`.
#[cfg(feature = "trash_purge")]
pub(crate) async fn purge_trash_until(
    pool: &PgPool,
    now: chrono::DateTime<chrono::Utc>,
    stop_at: std::time::Instant,
) -> crate::crm_trash::PurgeReport {
    let access = std::sync::Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
        entity_access_outbound::PgAccessRepository::new(pool.clone()),
    ));
    let databases = databases_outbound::wiring::build_service(
        pool.clone(),
        access,
        databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
        macro_event_broker_core::NoopMacroEventBroker,
    );
    crate::crm_trash::CrmTrashPurge::new(pool.clone(), databases)
        .purge_expired(now, 10, stop_at)
        .await
}

#[derive(Debug)]
pub(super) struct StaticSelectiveGate(pub(super) bool);

#[async_trait::async_trait]
impl crm_core::email_policy_api::SelectiveEmailGate for StaticSelectiveGate {
    async fn enabled_for(&self, _user: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

#[derive(Debug)]
pub(super) struct StaticMultiInboxGate(pub(super) bool);

#[async_trait::async_trait]
impl crm_core::email_privacy::MultiInboxEmailGate for StaticMultiInboxGate {
    async fn enabled_for(&self, _user: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

pub(super) fn user_team_receipt(
    team_id: Uuid,
    user_id: &str,
    role: entity_access_core::models::TeamRole,
) -> crm_core::auth::CrmTeamReceipt<entity_access_core::models::MemberTeamRole> {
    use macro_user_id::cowlike::CowLike;
    let parsed = macro_user_id::user_id::MacroUserIdStr::parse_from_str(user_id)
        .unwrap()
        .into_owned();
    crm_core::auth::CrmTeamReceipt::from_team_receipt(
        entity_access_core::models::EntityAccessReceipt::<
            entity_access_core::models::MemberTeamRole,
        >::try_new_authenticated_user(
            parsed,
            entity_access_core::models::Entity {
                entity_id: team_id.to_string(),
                entity_type: entity_access_core::models::EntityType::Team,
            },
            entity_access_core::models::EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}
