use super::*;
use crate::{entity_properties_get_query, entity_property_queries};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_types::service::property_value::PropertyValue;

const OWNER: &str = "macro|user1@test.com";
const DESCRIPTION_DEFINITION: Uuid = Uuid::from_u128(0x8888_8888_8888_8888_8888_8888_8888_8888);

/// A database with one table, placing the description definition, and one
/// row; returns `(database_id, row_id)`.
async fn insert_row(pool: &Pool<Postgres>) -> anyhow::Result<(Uuid, Uuid)> {
    let database_id = Uuid::now_v7();
    let table_id = Uuid::now_v7();
    let row_id = Uuid::now_v7();
    sqlx::query!(
        r#"WITH storage AS (INSERT INTO databases (id) VALUES ($1) RETURNING id)
           INSERT INTO database_entities (database_id, name, user_id) SELECT id, 'db', $2 FROM storage"#,
        database_id,
        OWNER,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO database_tables (id, database_id, name, position) VALUES ($1, $2, 't', 'a')"#,
        table_id,
        database_id,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO database_columns (id, table_id, property_definition_id, position) VALUES ($1, $2, $3, 'a')"#,
        Uuid::now_v7(),
        table_id,
        DESCRIPTION_DEFINITION,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO database_rows (id, table_id, position) VALUES ($1, $2, 'a')"#,
        row_id,
        table_id,
    )
    .execute(pool)
    .await?;
    Ok((database_id, row_id))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("properties"))
)]
async fn database_row_owner_and_trash_come_from_its_database(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let (database_id, row_id) = insert_row(&pool).await?;

    let (owner, deleted) =
        get_owner_and_deleted(&pool, &row_id.to_string(), EntityType::DatabaseRow).await?;
    assert_eq!(owner, OWNER);
    assert!(!deleted);

    sqlx::query!(
        "UPDATE database_entities SET trashed_at = now() WHERE database_id = $1",
        database_id
    )
    .execute(&pool)
    .await?;
    let (_, deleted) =
        get_owner_and_deleted(&pool, &row_id.to_string(), EntityType::DatabaseRow).await?;
    assert!(deleted);

    assert!(
        get_owner_and_deleted(&pool, &Uuid::now_v7().to_string(), EntityType::DatabaseRow)
            .await
            .is_err()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("properties"))
)]
async fn database_row_cells_round_trip_through_entity_properties(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let (_, row_id) = insert_row(&pool).await?;
    let row_id = row_id.to_string();

    entity_property_queries::upsert_entity_property(
        &pool,
        &row_id,
        EntityType::DatabaseRow,
        DESCRIPTION_DEFINITION,
        Some(PropertyValue::Str("hello".to_string())),
    )
    .await?;

    let properties = entity_properties_get_query::get_entity_properties_values(
        &pool,
        &row_id,
        EntityType::DatabaseRow,
        None,
    )
    .await?;
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].property.entity_type, EntityType::DatabaseRow);
    assert_eq!(
        properties[0].value,
        Some(PropertyValue::Str("hello".to_string()))
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_reference_visibility_allows_all_team_records_and_blocks_only_invisible_private_records(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let team_owner = "macro|owner@example.com";
    let member_with_crm = "macro|member@example.com";
    let member_no_crm = "macro|nocrm@example.com";

    for (macro_id, email, role, crm_access, create_team) in [
        (team_owner, "owner@example.com", "owner", true, true),
        (member_with_crm, "member@example.com", "member", true, false),
        (member_no_crm, "nocrm@example.com", "member", false, false),
    ] {
        let user_uuid = Uuid::now_v7();
        sqlx::query(
            r#"INSERT INTO "macro_user" (id, username, email, stripe_customer_id)
               VALUES ($1, $2, $2, $3)"#,
        )
        .bind(user_uuid)
        .bind(email)
        .bind(format!("cus_{user_uuid}"))
        .execute(&pool)
        .await?;
        sqlx::query(
            r#"INSERT INTO "User" (id, email, name, "stripeCustomerId", macro_user_id)
               VALUES ($1, $2, $2, $3, $4)"#,
        )
        .bind(macro_id)
        .bind(email)
        .bind(format!("cus_{user_uuid}"))
        .bind(user_uuid)
        .execute(&pool)
        .await?;
        if create_team {
            sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'Example Team', $2)")
                .bind(team_id)
                .bind(macro_id)
                .execute(&pool)
                .await?;
        }
        sqlx::query(
            "INSERT INTO team_user (user_id, team_id, team_role, crm_access)
             VALUES ($1, $2, $3::team_role, $4)",
        )
        .bind(macro_id)
        .bind(team_id)
        .bind(role)
        .bind(crm_access)
        .execute(&pool)
        .await?;
    }

    let team_company = Uuid::now_v7();
    let archived_team_company = Uuid::now_v7();
    let member_private_company = Uuid::now_v7();
    let archived_member_private_company = Uuid::now_v7();
    for (id, hidden, visibility, owner) in [
        (team_company, false, "team", None),
        (archived_team_company, true, "team", None),
        (
            member_private_company,
            false,
            "private",
            Some(member_with_crm),
        ),
        (
            archived_member_private_company,
            true,
            "private",
            Some(member_with_crm),
        ),
    ] {
        sqlx::query!(
            "INSERT INTO crm_companies (id, team_id, hidden, visibility, user_id, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, $5, now(), now())",
            id,
            team_id,
            hidden,
            visibility,
            owner,
        )
        .execute(&pool)
        .await?;
    }

    let team_contact = Uuid::now_v7();
    let member_private_contact = Uuid::now_v7();
    let inherited_private_contact = Uuid::now_v7();
    for (id, company_id, email, visibility, owner) in [
        (
            team_contact,
            Some(team_company),
            "team@example.com",
            "team",
            None,
        ),
        (
            member_private_contact,
            Some(team_company),
            "priv@example.com",
            "private",
            Some(member_with_crm),
        ),
        (
            inherited_private_contact,
            Some(member_private_company),
            "inh@example.com",
            "team",
            None,
        ),
    ] {
        sqlx::query!(
            "INSERT INTO crm_contacts (id, team_id, company_id, email, hidden, visibility, user_id, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, false, $5, $6, now(), now())",
            id,
            team_id,
            company_id,
            email,
            visibility,
            owner,
        )
        .execute(&pool)
        .await?;
    }

    let missing_id = Uuid::now_v7();
    let team_companies = [team_company, archived_team_company, missing_id];
    let team_contacts = [team_contact, missing_id];

    // Team/channel bots (`None`), members without CRM access, plain members, and owners all succeed on
    // Team-visible records (including archived Team companies) and missing IDs.
    for actor in [
        None,
        Some(member_no_crm),
        Some(member_with_crm),
        Some(team_owner),
    ] {
        assert!(
            !has_invisible_private_crm_reference(&pool, actor, &team_companies, &team_contacts)
                .await?,
            "actor {actor:?} must be allowed on Team-visible and archived Team CRM records"
        );
    }

    // The private owner with CRM access can reference their active private company, private contact,
    // and contact under their private company.
    assert!(
        !has_invisible_private_crm_reference(
            &pool,
            Some(member_with_crm),
            &[member_private_company],
            &[member_private_contact, inherited_private_contact],
        )
        .await?
    );

    // Plain-member owner cannot see their own archived private company.
    assert!(
        has_invisible_private_crm_reference(
            &pool,
            Some(member_with_crm),
            &[archived_member_private_company],
            &[],
        )
        .await?
    );

    // Team/channel bots (`None`), members without CRM access, and even the team owner are refused on
    // another member's private company, private contact, and contact under a private company.
    for actor in [None, Some(member_no_crm), Some(team_owner)] {
        assert!(
            has_invisible_private_crm_reference(&pool, actor, &[member_private_company], &[])
                .await?,
            "actor {actor:?} must be refused on private company"
        );
        assert!(
            has_invisible_private_crm_reference(&pool, actor, &[], &[member_private_contact])
                .await?,
            "actor {actor:?} must be refused on private contact"
        );
        assert!(
            has_invisible_private_crm_reference(&pool, actor, &[], &[inherited_private_contact])
                .await?,
            "actor {actor:?} must be refused on contact under private company"
        );
    }

    Ok(())
}
