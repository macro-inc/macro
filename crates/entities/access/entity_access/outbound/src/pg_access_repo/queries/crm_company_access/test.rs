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

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_company_access_returns_view_member_facts(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, false).await?;

    let access = get_team_crm_company_access(&pool, &company_id, &TEAM_ALPHA).await?;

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
async fn team_crm_company_access_denies_hidden_company(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, true).await?;

    let access = get_team_crm_company_access(&pool, &company_id, &TEAM_ALPHA).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn team_crm_company_access_denies_other_team(pool: PgPool) -> anyhow::Result<()> {
    let company_id = Uuid::new_v4();
    insert_company(&pool, company_id, TEAM_ALPHA, false).await?;

    let access = get_team_crm_company_access(&pool, &company_id, &TEAM_BETA).await?;

    assert_eq!(access, None);
    Ok(())
}

mod member_access;
mod merged;

/// The batch answers each company as the single-company query does, for a
/// member (refused hidden), an admin (sees hidden), someone on another team
/// and someone on no team.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn crm_companies_access_matches_single_company_access(pool: PgPool) -> anyhow::Result<()> {
    let visible = Uuid::new_v4();
    let hidden = Uuid::new_v4();
    let other_team = Uuid::new_v4();
    insert_company(&pool, visible, TEAM_ALPHA, false).await?;
    insert_company(&pool, hidden, TEAM_ALPHA, true).await?;
    insert_company(&pool, other_team, TEAM_BETA, false).await?;
    let ids = [visible, hidden, other_team, Uuid::new_v4()];

    // The user_team fixture's users, by the local part of their address.
    for name in ["member", "admin", "multi", "noteam"] {
        let email = format!("{name}@{FIXTURE_DOMAIN}");
        let user = macro_user_id::user_id::MacroUserIdStr::try_from_email(&email)?;
        let batch = get_crm_companies_access(&pool, &ids, &user).await?;
        for id in ids {
            let single = get_crm_company_access(&pool, &id, &user).await?;
            assert_eq!(batch.get(&id).copied(), single, "{email} on {id}");
        }
    }
    Ok(())
}
