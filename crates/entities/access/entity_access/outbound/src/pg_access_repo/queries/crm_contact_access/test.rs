use super::*;
use entity_access_core::models::AccessLevel;
use entity_access_core::models::TeamRole;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

const TEAM_ALPHA: Uuid = Uuid::from_u128(0x000000000000000000000000000ea001);
const TEAM_BETA: Uuid = Uuid::from_u128(0x000000000000000000000000000ea002);
/// The domain of the user_team fixture's addresses.
const FIXTURE_DOMAIN: &str = "team.com";

async fn insert_company(
    pool: &PgPool,
    company_id: Uuid,
    team_id: Uuid,
    hidden: bool,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO crm_companies (
            id,
            team_id,
            hidden,
            first_interaction,
            last_interaction
        )
        VALUES ($1, $2, $3, now(), now())
        "#,
        company_id,
        team_id,
        hidden,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn insert_contact(
    pool: &PgPool,
    contact_id: Uuid,
    company_id: Uuid,
    hidden: bool,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO crm_contacts (
            id,
            company_id,
            email,
            hidden,
            first_interaction,
            last_interaction
        )
        VALUES ($1, $2, $3, $4, now(), now())
        "#,
        contact_id,
        company_id,
        format!("contact-{contact_id}@example.com"),
        hidden,
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_contact_access_returns_view_member_facts(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, false).await?;
    insert_contact(&pool, contact_id, company_id, false).await?;

    let access = get_team_crm_contact_access(&pool, &contact_id, &TEAM_ALPHA).await?;

    assert_eq!(
        access,
        Some(CrmEntityAccess {
            access_level: AccessLevel::View,
            team_id: TEAM_ALPHA,
            team_role: TeamRole::Member,
        })
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_contact_access_denies_hidden_contact(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, false).await?;
    insert_contact(&pool, contact_id, company_id, true).await?;

    let access = get_team_crm_contact_access(&pool, &contact_id, &TEAM_ALPHA).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_contact_access_denies_hidden_parent_company(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, true).await?;
    insert_contact(&pool, contact_id, company_id, false).await?;

    let access = get_team_crm_contact_access(&pool, &contact_id, &TEAM_ALPHA).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_contact_access_denies_other_team(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, false).await?;
    insert_contact(&pool, contact_id, company_id, false).await?;

    let access = get_team_crm_contact_access(&pool, &contact_id, &TEAM_BETA).await?;

    assert_eq!(access, None);
    Ok(())
}

/// The batch answers each contact as the single-contact query does,
/// including contacts hidden themselves or through their company.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn crm_contacts_access_matches_single_contact_access(pool: PgPool) -> anyhow::Result<()> {
    let company = Uuid::new_v4();
    let hidden_company = Uuid::new_v4();
    let other_company = Uuid::new_v4();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    insert_company(&pool, hidden_company, TEAM_ALPHA, true).await?;
    insert_company(&pool, other_company, TEAM_BETA, false).await?;
    let visible = Uuid::new_v4();
    let hidden = Uuid::new_v4();
    let under_hidden = Uuid::new_v4();
    let other_team = Uuid::new_v4();
    insert_contact(&pool, visible, company, false).await?;
    insert_contact(&pool, hidden, company, true).await?;
    insert_contact(&pool, under_hidden, hidden_company, false).await?;
    insert_contact(&pool, other_team, other_company, false).await?;
    let ids = [visible, hidden, under_hidden, other_team, Uuid::new_v4()];

    // The user_team fixture's users, by the local part of their address.
    for name in ["member", "admin", "multi", "noteam"] {
        let email = format!("{name}@{FIXTURE_DOMAIN}");
        let user = macro_user_id::user_id::MacroUserIdStr::try_from_email(&email)?;
        let batch = get_crm_contacts_access(&pool, &ids, &user).await?;
        for id in ids {
            let single = get_crm_contact_access(&pool, &id, &user).await?;
            assert_eq!(batch.get(&id).copied(), single, "{email} on {id}");
        }
    }
    Ok(())
}

mod merged;
