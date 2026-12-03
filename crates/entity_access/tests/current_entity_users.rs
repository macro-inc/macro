//! An entity's audience as production reads it: the compiled library has its
//! per-entity audience cache on, unlike the crate's unit tests. That cache is
//! shared by the whole test binary and keyed by entity, so only this test may
//! read this document.

use entity_access::{
    domain::{
        models::EntityType,
        ports::{EntityAccessService, EntityAudienceLookup},
        service::EntityAccessServiceImpl,
    },
    outbound::PgAccessRepository,
};
use macro_user_id::user_id::MacroUserIdStr;

use sqlx::PgPool;
use uuid::Uuid;

const DOCUMENT_ID: Uuid = uuid::uuid!("00000000-0000-0000-0000-00000000d0c1");
const STAYS: &str = "macro|stays@example.com";
const LEAVES: &str = "macro|leaves@example.com";

fn sorted(users: Vec<MacroUserIdStr<'static>>) -> Vec<String> {
    let mut users = users
        .into_iter()
        .map(|user| user.to_string())
        .collect::<Vec<_>>();
    users.sort();
    users
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn the_current_audience_sees_a_revoked_grant_that_the_cached_audience_has_not(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let id = DOCUMENT_ID.to_string();
    sqlx::query!(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
         SELECT $1, 'document', source_id, 'user', 'view' FROM UNNEST($2::text[]) source_id",
        DOCUMENT_ID,
        &[STAYS.to_string(), LEAVES.to_string()],
    )
    .execute(&pool)
    .await?;

    let before = sorted(
        service
            .get_users_by_entity(&id, EntityType::Document)
            .await?,
    );
    assert_eq!(before, vec![LEAVES.to_string(), STAYS.to_string()]);
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND source_id = $2",
        DOCUMENT_ID,
        LEAVES,
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        sorted(
            service
                .get_users_by_entity(&id, EntityType::Document)
                .await?
        ),
        before,
        "the cached audience still lists the revoked viewer"
    );
    assert_eq!(
        sorted(
            service
                .get_current_entity_users(EntityType::Document, &id)
                .await?
        ),
        vec![STAYS.to_string()]
    );
    assert!(
        service
            .get_current_entity_users(EntityType::Document, "not-a-uuid")
            .await?
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn an_initiatives_current_audience_includes_its_team_link(
    pool: PgPool,
) -> anyhow::Result<()> {
    // The owner's teammate holds no grant: the TEAM link alone lets them see
    // it, as Soup lists it (`initiative/by_ids.sql`).
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ('00000000-0000-0000-0000-0000000000a1', 'macro|owner@example.com', 'owner@example.com', 'a1'),
               ('00000000-0000-0000-0000-0000000000a2', 'macro|teammate@example.com', 'teammate@example.com', 'a2');
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|owner@example.com', 'owner@example.com', '00000000-0000-0000-0000-0000000000a1'),
               ('macro|teammate@example.com', 'teammate@example.com', '00000000-0000-0000-0000-0000000000a2');
        INSERT INTO team (id, name, owner_id)
        VALUES ('00000000-0000-0000-0000-0000000000b1', 'Team', 'macro|owner@example.com');
        INSERT INTO team_user (user_id, team_id, team_role)
        VALUES ('macro|owner@example.com', '00000000-0000-0000-0000-0000000000b1', 'owner'),
               ('macro|teammate@example.com', '00000000-0000-0000-0000-0000000000b1', 'member');
        INSERT INTO "SharePermission" (id, "linkShare", "createdAt", "updatedAt")
        VALUES ('current-users-team-link', 'TEAM', now(), now());
        INSERT INTO initiative (id, name, owner_user_id, share_permission_id)
        VALUES ('00000000-0000-0000-0000-0000000000c1', 'Project', 'macro|owner@example.com', 'current-users-team-link');
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('00000000-0000-0000-0000-0000000000c1', 'initiative', 'macro|owner@example.com', 'user', 'owner');
        "#,
    )
    .execute(&pool)
    .await?;
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));

    assert_eq!(
        sorted(
            service
                .get_current_entity_users(
                    EntityType::Initiative,
                    "00000000-0000-0000-0000-0000000000c1"
                )
                .await?
        ),
        vec![
            "macro|owner@example.com".to_string(),
            "macro|teammate@example.com".to_string()
        ]
    );
    Ok(())
}
