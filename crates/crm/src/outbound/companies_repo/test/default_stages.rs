use super::helpers::*;
use crate::domain::auth::CrmTeamReceipt;
use crate::domain::model::{CrmTeamSettingsPatch, TeamStage};
use crate::domain::stages::{
    CRM_TEAM_STAGE_DEFINITION_NAME, CrmStageService, CrmStageServiceImpl, DefaultStageStore,
    StageInput,
};
use crate::outbound::companies_repo::*;
use entity_access::domain::models::{
    Entity, EntityAccessReceipt, EntityPermission, EntityType, MemberTeamRole, TeamRole,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|stage-owner@example.com";

async fn owner_receipt(pool: &PgPool) -> CrmTeamReceipt<MemberTeamRole> {
    let team_id = Uuid::now_v7();
    seed_team(pool, team_id, OWNER).await.unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')",
        team_id,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
    let user = MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned();
    CrmTeamReceipt::from_team_receipt(
        EntityAccessReceipt::<MemberTeamRole>::try_new_authenticated_user(
            user,
            Entity {
                entity_id: team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole {
                role: TeamRole::Owner,
            },
        )
        .unwrap(),
    )
    .unwrap()
}

fn stages(labels: &[&str]) -> Vec<TeamStage> {
    labels
        .iter()
        .map(|label| TeamStage {
            id: Uuid::now_v7(),
            label: (*label).to_owned(),
        })
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn default_stages_round_trip_and_clear(pool: PgPool) -> anyhow::Result<()> {
    let access = owner_receipt(&pool).await;
    let team_id = access.team_id();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    assert_eq!(repo.default_stages(&access).await?, None);

    let list = stages(&["Discovery", "Won"]);
    let patch = CrmTeamSettingsPatch {
        default_stages: Some(Some(list.clone())),
        ..Default::default()
    };
    assert_eq!(
        repo.update_team_settings(&team_id, &patch)
            .await?
            .default_stages,
        Some(list.clone())
    );
    assert_eq!(repo.default_stages(&access).await?, Some(list.clone()));

    let other = CrmTeamSettingsPatch {
        exclude_personal_emails: Some(false),
        ..Default::default()
    };
    repo.update_team_settings(&team_id, &other).await?;
    assert_eq!(repo.default_stages(&access).await?, Some(list));

    let clear = CrmTeamSettingsPatch {
        default_stages: Some(None),
        ..Default::default()
    };
    repo.update_team_settings(&team_id, &clear).await?;
    assert_eq!(repo.default_stages(&access).await?, None);
    Ok(())
}

/// Before the default stages moved to team settings, Reset deleted the
/// team's stage definition and a removed stage stripped its value from every
/// company. Neither now reaches the definition or the companies.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn editing_and_resetting_stages_keep_company_values(pool: PgPool) -> anyhow::Result<()> {
    let access = owner_receipt(&pool).await;
    let team_id = access.team_id();
    let definition = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, $3, 'SELECT_STRING', false, false)",
        definition,
        team_id,
        CRM_TEAM_STAGE_DEFINITION_NAME
    )
    .execute(&pool)
    .await?;
    let list = stages(&["Discovery", "Won"]);
    for (order, stage) in list.iter().enumerate() {
        sqlx::query!(
            "INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, $3, $4)",
            stage.id,
            definition,
            stage.label,
            order as i32
        )
        .execute(&pool)
        .await?;
    }
    let company = insert_company(&pool, team_id, true, &["deal.example.com"]).await?;
    let value = json!({"type": "SelectOption", "value": [list[1].id]});
    sqlx::query!(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'COMPANY', $3, $4)",
        Uuid::now_v7(),
        company.to_string(),
        definition,
        value
    )
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.update_team_settings(
        &team_id,
        &CrmTeamSettingsPatch {
            default_stages: Some(Some(list.clone())),
            ..Default::default()
        },
    )
    .await?;
    let service = CrmStageServiceImpl::new(repo.clone());

    let edited = service
        .replace_stages(
            &access,
            vec![
                StageInput {
                    id: Some(list[0].id),
                    label: "Qualifying".into(),
                },
                StageInput {
                    id: None,
                    label: "Signed".into(),
                },
            ],
        )
        .await?;
    assert!(edited.customized);
    assert_eq!(edited.stages[0].id, list[0].id);
    assert_eq!(
        repo.default_stages(&access).await?,
        Some(edited.stages.clone())
    );
    service.reset_stages(&access).await?;
    assert_eq!(repo.default_stages(&access).await?, None);
    assert!(!service.default_stages(&access).await?.customized);

    let options = sqlx::query_scalar!(
        r#"SELECT string_value AS "label!" FROM property_options WHERE property_definition_id = $1 ORDER BY display_order"#,
        definition
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(options, ["Discovery", "Won"]);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT values FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = $2",
            company.to_string(),
            definition
        )
        .fetch_one(&pool)
        .await?,
        Some(value)
    );
    Ok(())
}
