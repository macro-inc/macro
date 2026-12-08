use super::*;
use crate::PgAccessRepository;
use entity_access_core::{
    models::EntityType, ports::EntityAccessService, service::EntityAccessServiceImpl,
};

/// Records that `retired_id` was merged into `survivor_id`.
async fn insert_alias(pool: &PgPool, retired_id: Uuid, survivor_id: Uuid) -> anyhow::Result<()> {
    let merge_id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO crm_merges (
            id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
        )
        SELECT $1, team_id, 'macro|admin@example.com', 'contact', $2, 'fingerprint', $3, ARRAY[$4]::uuid[], '{}'
        FROM crm_contacts WHERE id = $3
        "#,
        merge_id,
        Uuid::now_v7(),
        survivor_id,
        retired_id,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id) VALUES ($1, $2, $3)",
        retired_id,
        survivor_id,
        merge_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn current_id(pool: &PgPool, id: &str, entity_type: EntityType) -> anyhow::Result<String> {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    Ok(service.current_entity_id(id, entity_type).await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn an_old_id_names_the_contact_it_was_merged_into(pool: PgPool) -> anyhow::Result<()> {
    let company = Uuid::now_v7();
    let survivor = Uuid::now_v7();
    let retired = Uuid::now_v7();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    insert_contact(&pool, survivor, company, false).await?;
    insert_alias(&pool, retired, survivor).await?;
    let (survivor, retired) = (survivor.to_string(), retired.to_string());

    let contact = EntityType::CrmContact;
    assert_eq!(current_id(&pool, &retired, contact).await?, survivor);
    assert_eq!(current_id(&pool, &survivor, contact).await?, survivor);
    assert_eq!(
        current_id(&pool, "not-a-uuid", contact).await?,
        "not-a-uuid"
    );
    assert_eq!(
        current_id(&pool, &retired, EntityType::CrmCompany).await?,
        retired
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn an_old_id_names_nothing_once_its_contact_is_deleted(pool: PgPool) -> anyhow::Result<()> {
    let company = Uuid::now_v7();
    let survivor = Uuid::now_v7();
    let retired = Uuid::now_v7();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    insert_contact(&pool, survivor, company, false).await?;
    insert_alias(&pool, retired, survivor).await?;

    sqlx::query!("DELETE FROM crm_contacts WHERE id = $1", survivor)
        .execute(&pool)
        .await?;

    assert!(
        get_merged_crm_contact_ids(&pool, &[retired])
            .await?
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn access_is_never_granted_through_an_old_id(pool: PgPool) -> anyhow::Result<()> {
    let company = Uuid::now_v7();
    let survivor = Uuid::now_v7();
    let retired = Uuid::now_v7();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    insert_contact(&pool, survivor, company, false).await?;
    insert_alias(&pool, retired, survivor).await?;

    let admin = sqlx::query_scalar!(
        "SELECT user_id FROM team_user WHERE team_id = $1 AND team_role = 'admin'",
        TEAM_ALPHA,
    )
    .fetch_one(&pool)
    .await?;
    let admin = MacroUserId::parse_from_str(&admin).unwrap().lowercase();
    let current = get_crm_contact_access(&pool, &survivor, &admin).await?;
    assert!(current.is_some());
    assert_eq!(get_crm_contact_access(&pool, &retired, &admin).await?, None);
    assert_eq!(
        get_team_crm_contact_access(&pool, &retired, &TEAM_ALPHA).await?,
        None
    );
    Ok(())
}

/// The `role` member of `team_id` in the fixture.
async fn team_user(pool: &PgPool, team_id: Uuid, role: &str) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar!(
        "SELECT user_id FROM team_user WHERE team_id = $1 AND team_role::text = $2",
        team_id,
        role,
    )
    .fetch_one(pool)
    .await?)
}

/// The CRM keys among `keys` whose activity `user` can see now.
async fn history(
    pool: &PgPool,
    user: &str,
    keys: &[(EntityType, String)],
) -> anyhow::Result<std::collections::HashSet<(EntityType, String)>> {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let user = MacroUserId::parse_from_str(user)?.lowercase();
    Ok(service.visible_crm_history(&user, keys).await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn a_merged_contacts_activity_shows_to_whoever_can_see_the_contact_it_became(
    pool: PgPool,
) -> anyhow::Result<()> {
    let company = Uuid::now_v7();
    let (survivor, retired) = (Uuid::now_v7(), Uuid::now_v7());
    let (archived, archived_retired) = (Uuid::now_v7(), Uuid::now_v7());
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    insert_contact(&pool, survivor, company, false).await?;
    insert_alias(&pool, retired, survivor).await?;
    insert_contact(&pool, archived, company, true).await?;
    insert_alias(&pool, archived_retired, archived).await?;
    let key = |id: Uuid| (EntityType::CrmContact, id.to_string());
    let keys = [key(retired), key(archived_retired), key(survivor)];
    let member = team_user(&pool, TEAM_ALPHA, "member").await?;
    let admin = team_user(&pool, TEAM_ALPHA, "admin").await?;
    let outsider = team_user(&pool, TEAM_BETA, "owner").await?;

    assert_eq!(
        history(&pool, &member, &keys).await?,
        [key(retired), key(survivor)].into()
    );
    assert_eq!(history(&pool, &admin, &keys).await?, keys.clone().into());
    assert!(history(&pool, &outsider, &keys).await?.is_empty());
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        member
    )
    .execute(&pool)
    .await?;
    assert!(history(&pool, &member, &keys).await?.is_empty());

    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let admin = MacroUserId::parse_from_str(&admin)?.lowercase();
    assert!(
        service
            .visible_crm_entities(&admin, &[key(retired)])
            .await?
            .is_empty(),
        "an old id still opens nothing by itself"
    );
    Ok(())
}
