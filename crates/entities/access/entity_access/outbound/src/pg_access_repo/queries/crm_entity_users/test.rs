use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

const TEAM_ALPHA: Uuid = Uuid::from_u128(0x000000000000000000000000000ea001);

async fn insert_company(pool: &PgPool, hidden: bool) -> anyhow::Result<Uuid> {
    let company_id = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, hidden, first_interaction, last_interaction)
        VALUES ($1, $2, $3, now(), now())",
        company_id,
        TEAM_ALPHA,
        hidden,
    )
    .execute(pool)
    .await?;
    Ok(company_id)
}

async fn insert_contact(pool: &PgPool, company_id: Uuid, hidden: bool) -> anyhow::Result<Uuid> {
    let contact_id = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, company_id, email, hidden, first_interaction, last_interaction)
        VALUES ($1, $2, $3, $4, now(), now())",
        contact_id,
        company_id,
        format!("{contact_id}@example.com"),
        hidden,
    )
    .execute(pool)
    .await?;
    Ok(contact_id)
}

async fn users(pool: &PgPool, id: Uuid, entity_type: EntityType) -> Vec<String> {
    let mut users: Vec<String> = get_crm_entity_users(pool, &id, entity_type)
        .await
        .unwrap()
        .into_iter()
        .map(|user| user.as_ref().to_owned())
        .collect();
    users.sort();
    users
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn visible_records_reach_the_whole_team(pool: PgPool) -> anyhow::Result<()> {
    let company = insert_company(&pool, false).await?;
    let contact = insert_contact(&pool, company, false).await?;
    let team = vec![
        "macro|admin@team.com".to_owned(),
        "macro|member@team.com".to_owned(),
        "macro|owner@team.com".to_owned(),
    ];
    assert_eq!(users(&pool, company, EntityType::CrmCompany).await, team);
    assert_eq!(users(&pool, contact, EntityType::CrmContact).await, team);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn hidden_records_exclude_plain_members(pool: PgPool) -> anyhow::Result<()> {
    let hidden_company = insert_company(&pool, true).await?;
    let contact_of_hidden = insert_contact(&pool, hidden_company, false).await?;
    let visible_company = insert_company(&pool, false).await?;
    let hidden_contact = insert_contact(&pool, visible_company, true).await?;
    let admins = vec![
        "macro|admin@team.com".to_owned(),
        "macro|owner@team.com".to_owned(),
    ];
    assert_eq!(
        users(&pool, hidden_company, EntityType::CrmCompany).await,
        admins
    );
    assert_eq!(
        users(&pool, contact_of_hidden, EntityType::CrmContact).await,
        admins
    );
    assert_eq!(
        users(&pool, hidden_contact, EntityType::CrmContact).await,
        admins
    );
    assert!(
        users(&pool, Uuid::new_v4(), EntityType::CrmCompany)
            .await
            .is_empty()
    );
    Ok(())
}
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn private_records_and_private_parent_contacts_reach_only_their_owner(
    pool: PgPool,
) -> anyhow::Result<()> {
    let member_owned = format!("macro|member@{}", "team.com");
    let member = member_owned.as_str();
    let priv_company = insert_company(&pool, false).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        priv_company,
        member,
    )
    .execute(&pool)
    .await?;
    let inherited_contact = insert_contact(&pool, priv_company, false).await?;

    let team_company = insert_company(&pool, false).await?;
    let priv_child = insert_contact(&pool, team_company, false).await?;
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        priv_child,
        member,
    )
    .execute(&pool)
    .await?;

    let priv_unfiled = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, email, hidden, visibility, user_id, first_interaction, last_interaction)
         VALUES ($1, $2, 'priv-unfiled@example.com', false, 'private', $3, now(), now())",
        priv_unfiled,
        TEAM_ALPHA,
        member,
    )
    .execute(&pool)
    .await?;

    let only_owner = vec![member.to_owned()];
    assert_eq!(
        users(&pool, priv_company, EntityType::CrmCompany).await,
        only_owner
    );
    for cid in [inherited_contact, priv_child, priv_unfiled] {
        assert_eq!(
            users(&pool, cid, EntityType::CrmContact).await,
            only_owner,
            "contact {cid}"
        );
    }

    // Revoking CRM access from the plain-member owner also drops them from the audience.
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1 AND user_id = $2",
        TEAM_ALPHA,
        member,
    )
    .execute(&pool)
    .await?;
    assert!(
        users(&pool, priv_company, EntityType::CrmCompany)
            .await
            .is_empty()
    );
    assert!(
        users(&pool, priv_child, EntityType::CrmContact)
            .await
            .is_empty()
    );
    Ok(())
}

async fn make_company_private(pool: &PgPool, id: Uuid, owner: &str) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        id,
        owner,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn make_contact_private(pool: &PgPool, id: Uuid, owner: &str) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        id,
        owner,
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("user_team"))
)]
async fn private_records_reach_only_their_owner(pool: PgPool) -> anyhow::Result<()> {
    let owner = "macro|private@example.com";
    let macro_user = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'private', 'private@example.com', 'fixture_private')",
        macro_user
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'private@example.com', $2)"#,
        owner,
        macro_user
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        owner,
        TEAM_ALPHA
    )
    .execute(&pool)
    .await?;
    let private_company = insert_company(&pool, false).await?;
    make_company_private(&pool, private_company, owner).await?;
    let contact_of_private = insert_contact(&pool, private_company, false).await?;
    let team_company = insert_company(&pool, false).await?;
    let private_contact = insert_contact(&pool, team_company, false).await?;
    make_contact_private(&pool, private_contact, owner).await?;
    let only_owner = vec![owner.to_owned()];

    assert_eq!(
        users(&pool, private_company, EntityType::CrmCompany).await,
        only_owner,
        "team admins and owners don't see another member's private company"
    );
    assert_eq!(
        users(&pool, contact_of_private, EntityType::CrmContact).await,
        only_owner,
        "a person at a private company is private with it"
    );
    assert_eq!(
        users(&pool, private_contact, EntityType::CrmContact).await,
        only_owner
    );
    assert_eq!(
        users(&pool, team_company, EntityType::CrmCompany)
            .await
            .len(),
        4,
        "the private person's company stays visible to the team"
    );
    Ok(())
}
