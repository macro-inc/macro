use crate::sql_types::AccessLevel;
use permissions_types::share_permission::access_level::AccessLevel as DomainAccessLevel;

use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use permissions_types::share_permission::team_share::{TeamShareRequest, authorize_team_share};
use sqlx::PgPool;

fn project() -> Entity<'static> {
    EntityType::Project.with_entity_string("20000000-0000-0000-0000-000000000001".to_string())
}

fn document() -> Entity<'static> {
    EntityType::Document.with_entity_string("20000000-0000-0000-0000-000000000002".to_string())
}

fn initiative() -> Entity<'static> {
    EntityType::Initiative.with_entity_string("20000000-0000-0000-0000-000000000007".to_string())
}

fn chat() -> Entity<'static> {
    EntityType::Chat.with_entity_string("20000000-0000-0000-0000-000000000003".to_string())
}

fn agent_session() -> Entity<'static> {
    EntityType::AgentSession.with_entity_string("20000000-0000-0000-0000-000000000009".to_string())
}

fn active_call() -> Entity<'static> {
    EntityType::Call.with_entity_string("20000000-0000-0000-0000-000000000005".to_string())
}

fn archived_call() -> Entity<'static> {
    EntityType::Call.with_entity_string("20000000-0000-0000-0000-000000000006".to_string())
}

fn command(facts: &TeamShareFacts, level: Option<DomainAccessLevel>) -> AuthorizedTeamShareCommand {
    authorize_team_share(
        facts.owner.as_user(),
        facts,
        TeamShareRequest {
            access_level: Some(level),
            legacy_enabled: None,
        },
        TeamShareLevel::Edit,
    )
    .unwrap()
    .unwrap()
}

async fn direct_team_rows(
    tx: &mut Transaction<'_, Postgres>,
    entity_id: &Uuid,
    entity_type: EntityType,
    team_id: Uuid,
) -> sqlx::Result<Vec<DomainAccessLevel>> {
    sqlx::query_scalar!(
        r#"SELECT access_level AS "access_level: AccessLevel"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'team'
          AND source_id = $3 AND granted_from_project_id IS NULL
        ORDER BY access_level"#,
        entity_id,
        entity_type.as_ref(),
        team_id.to_string(),
    )
    .fetch_all(tx.as_mut())
    .await
    .map(|levels| levels.into_iter().map(DomainAccessLevel::from).collect())
}

async fn apply_comment_view_and_clear(
    tx: &mut Transaction<'_, Postgres>,
    entity: &Entity<'_>,
) -> rootcause::Result<()> {
    let uuid = Uuid::parse_str(&entity.entity_id)?;
    let facts = load_facts(tx, entity).await?;
    let team_id = facts
        .owner_team_id
        .expect("fixture owner belongs to a team");

    apply(tx, &command(&facts, Some(DomainAccessLevel::Comment))).await?;
    assert_eq!(
        direct_team_rows(tx, &uuid, entity.entity_type, team_id).await?,
        vec![DomainAccessLevel::Comment]
    );

    let facts = load_facts(tx, entity).await?;
    apply(tx, &command(&facts, Some(DomainAccessLevel::View))).await?;
    assert_eq!(
        direct_team_rows(tx, &uuid, entity.entity_type, team_id).await?,
        vec![DomainAccessLevel::View]
    );

    sqlx::query!(
        r#"INSERT INTO entity_access
            (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id)
        VALUES ($1, $2, $3, 'team', 'edit', '20000000-0000-0000-0000-000000000001')"#,
        uuid,
        entity.entity_type.as_ref(),
        team_id.to_string(),
    )
    .execute(tx.as_mut())
    .await?;

    let facts = load_facts(tx, entity).await?;
    apply(tx, &command(&facts, None)).await?;
    assert!(
        direct_team_rows(tx, &uuid, entity.entity_type, team_id)
            .await?
            .is_empty()
    );
    let inherited = sqlx::query_scalar!(
        r#"SELECT access_level AS "access_level: AccessLevel"
        FROM entity_access
        WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'team'
          AND granted_from_project_id IS NOT NULL"#,
        uuid,
        entity.entity_type.as_ref(),
    )
    .fetch_one(tx.as_mut())
    .await
    .map(DomainAccessLevel::from)?;
    assert_eq!(inherited, DomainAccessLevel::Edit);
    assert_eq!(load_facts(tx, entity).await?.current, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_inserts_updates_and_deletes_direct_team_entity_access(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    apply_comment_view_and_clear(&mut tx, &document()).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_inserts_updates_and_deletes_direct_team_entity_access_for_initiative(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    apply_comment_view_and_clear(&mut tx, &initiative()).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_inserts_updates_and_deletes_direct_team_entity_access_for_chat(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    apply_comment_view_and_clear(&mut tx, &chat()).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_inserts_updates_and_deletes_direct_team_entity_access_for_agent_sessions(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    apply_comment_view_and_clear(&mut tx, &agent_session()).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn legacy_session_facts_stay_valid_after_permission_initialization(
    pool: PgPool,
) -> rootcause::Result<()> {
    let entity = EntityType::AgentSession
        .with_entity_string("20000000-0000-0000-0000-000000000010".to_string());
    let mut tx = pool.begin().await?;
    let facts = load_facts(&mut tx, &entity).await?;
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);
    let authorized = command(&facts, Some(DomainAccessLevel::View));

    sqlx::query!(r#"INSERT INTO "SharePermission" (id) VALUES ('initialized-session')"#)
        .execute(tx.as_mut())
        .await?;
    sqlx::query!("UPDATE agent_session SET share_permission_id = 'initialized-session' WHERE id = '20000000-0000-0000-0000-000000000010'")
        .execute(tx.as_mut())
        .await?;

    apply(&mut tx, &authorized).await?;
    let current = load_facts(&mut tx, &entity).await?;
    assert_eq!(current.revision, 1);
    assert_eq!(current.current.unwrap().level, TeamShareLevel::View);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn database_without_permissions_is_shared_once_its_permission_exists(
    pool: PgPool,
) -> rootcause::Result<()> {
    let entity =
        EntityType::Database.with_entity_string("20000000-0000-0000-0000-000000000011".to_string());
    let mut tx = pool.begin().await?;
    sqlx::query!("INSERT INTO databases (id) VALUES ('20000000-0000-0000-0000-000000000011')")
        .execute(tx.as_mut())
        .await?;
    sqlx::query!("INSERT INTO database_entities (database_id, name, user_id) VALUES ('20000000-0000-0000-0000-000000000011', 'Database', 'macro|owner@example.com')")
        .execute(tx.as_mut())
        .await?;
    let facts = load_facts(&mut tx, &entity).await?;
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);
    let authorized = command(&facts, Some(DomainAccessLevel::Edit));

    sqlx::query!(r#"INSERT INTO "SharePermission" (id) VALUES ('database')"#)
        .execute(tx.as_mut())
        .await?;
    sqlx::query!("UPDATE database_entities SET share_permission_id = 'database' WHERE database_id = '20000000-0000-0000-0000-000000000011'")
        .execute(tx.as_mut())
        .await?;
    apply(&mut tx, &authorized).await?;
    assert_eq!(
        load_facts(&mut tx, &entity).await?.current,
        Some(TeamShareGrant {
            team_id: Uuid::parse_str("10000000-0000-0000-0000-000000000001")?,
            level: TeamShareLevel::Edit,
        })
    );

    apply_comment_view_and_clear(&mut tx, &entity).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_inserts_updates_and_deletes_direct_team_entity_access_for_calls(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    apply_comment_view_and_clear(&mut tx, &active_call()).await?;
    apply_comment_view_and_clear(&mut tx, &archived_call()).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn load_facts_prefers_active_call_over_archived_record_with_same_id(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    // Model the archive hand-off: an archived row with the active call's id and
    // permission, but a different creator, exists at the same time.
    sqlx::query!(
        r#"INSERT INTO call_records
            (id, channel_id, room_name, created_by, started_at, duration_ms, share_permission_id)
        VALUES ('20000000-0000-0000-0000-000000000005', '40000000-0000-0000-0000-000000000001',
            'active', 'macro|other@example.com', now(), 0, 'active-call')"#
    )
    .execute(tx.as_mut())
    .await?;

    let facts = load_facts(&mut tx, &active_call()).await?;

    assert_eq!(facts.owner.principal_id(), "macro|owner@example.com");
    assert_eq!(facts.current, None);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn initialize_call_grants_view_to_creator_team_or_nothing(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;

    // A creator on a team: View, attributed to that team, revision 1.
    let entity = active_call();
    let uuid = Uuid::parse_str(&entity.entity_id)?;
    let team_id = load_facts(&mut tx, &entity)
        .await?
        .owner_team_id
        .expect("fixture owner belongs to a team");
    initialize(&mut tx, &entity, TeamShareCreation::Call).await?;
    let facts = load_facts(&mut tx, &entity).await?;
    assert_eq!(
        facts.current,
        Some(TeamShareGrant {
            team_id,
            level: TeamShareLevel::View,
        })
    );
    assert_eq!(facts.revision, 1);
    assert_eq!(
        direct_team_rows(&mut tx, &uuid, EntityType::Call, team_id).await?,
        vec![DomainAccessLevel::View]
    );

    // A creator without a team: nothing is promised, revision stays 0.
    sqlx::query!("DELETE FROM team_user WHERE user_id = 'macro|owner@example.com'")
        .execute(tx.as_mut())
        .await?;
    let entity = archived_call();
    initialize(&mut tx, &entity, TeamShareCreation::Call).await?;
    let facts = load_facts(&mut tx, &entity).await?;
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn initialize_explicit_task_grants_edit_to_owner_team(pool: PgPool) -> rootcause::Result<()> {
    let entity = initiative();
    let uuid = Uuid::parse_str(&entity.entity_id)?;
    let mut tx = pool.begin().await?;

    let facts = load_facts(&mut tx, &entity).await?;
    let team_id = facts
        .owner_team_id
        .expect("fixture owner belongs to a team");
    assert_eq!(facts.current, None);
    assert_eq!(facts.revision, 0);

    initialize(&mut tx, &entity, TeamShareCreation::ExplicitTask).await?;

    let facts = load_facts(&mut tx, &entity).await?;
    assert_eq!(
        facts.current,
        Some(TeamShareGrant {
            team_id,
            level: TeamShareLevel::Edit,
        })
    );
    assert_eq!(facts.revision, 1);
    assert_eq!(
        direct_team_rows(&mut tx, &uuid, EntityType::Initiative, team_id).await?,
        vec![DomainAccessLevel::Edit]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../fixtures", scripts("team_share"))
)]
async fn apply_project_team_share_copies_and_clears_nested_contents(
    pool: PgPool,
) -> rootcause::Result<()> {
    let mut tx = pool.begin().await?;
    let entity = project();
    let project_id = entity.entity_id.as_ref();
    let nested_document = document();
    let document_id = Uuid::parse_str(&nested_document.entity_id)?;
    let nested_id = Uuid::from_u128(0x20000000_0000_0000_0000_000000000010);
    sqlx::query!(
        r#"UPDATE "Document" SET "projectId" = $1 WHERE id = $2"#,
        project_id,
        nested_document.entity_id.as_ref(),
    )
    .execute(tx.as_mut())
    .await?;
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "projectId")
        VALUES ($1, 'Later', 'macro|owner@example.com', $2)"#,
        nested_id.to_string(),
        project_id,
    )
    .execute(tx.as_mut())
    .await?;

    let facts = load_facts(&mut tx, &entity).await?;
    let team_id = facts
        .owner_team_id
        .expect("fixture owner belongs to a team");
    apply(&mut tx, &command(&facts, Some(DomainAccessLevel::Edit))).await?;

    let inherited = sqlx::query!(
        r#"SELECT entity_id, entity_type, access_level AS "access_level: AccessLevel"
        FROM entity_access
        WHERE granted_from_project_id = $1 AND source_type = 'team' AND source_id = $2
        ORDER BY entity_id"#,
        project_id,
        team_id.to_string(),
    )
    .fetch_all(tx.as_mut())
    .await?;
    assert_eq!(inherited.len(), 2);
    assert_eq!(inherited[0].entity_id, document_id);
    assert_eq!(inherited[0].entity_type, "document");
    assert_eq!(
        DomainAccessLevel::from(inherited[0].access_level),
        DomainAccessLevel::Edit
    );
    assert_eq!(inherited[1].entity_id, nested_id);
    assert_eq!(
        DomainAccessLevel::from(inherited[1].access_level),
        DomainAccessLevel::Edit
    );

    let stale_id = Uuid::from_u128(0x20000000_0000_0000_0000_000000000099);
    sqlx::query!(
        r#"INSERT INTO entity_access
            (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id)
        VALUES ($1, 'email_thread', $2, 'team', 'edit', $3)"#,
        stale_id,
        team_id.to_string(),
        project_id,
    )
    .execute(tx.as_mut())
    .await?;

    let facts = load_facts(&mut tx, &entity).await?;
    apply(&mut tx, &command(&facts, Some(DomainAccessLevel::View))).await?;
    let inherited = sqlx::query!(
        r#"SELECT entity_id, entity_type, access_level AS "access_level: AccessLevel"
        FROM entity_access
        WHERE granted_from_project_id = $1 AND source_type = 'team'
        ORDER BY entity_id"#,
        project_id,
    )
    .fetch_all(tx.as_mut())
    .await?;
    assert_eq!(inherited.len(), 2);
    assert_eq!(inherited[0].entity_id, document_id);
    assert_eq!(
        DomainAccessLevel::from(inherited[0].access_level),
        DomainAccessLevel::View
    );
    assert_eq!(inherited[1].entity_id, nested_id);
    assert_eq!(
        DomainAccessLevel::from(inherited[1].access_level),
        DomainAccessLevel::View
    );

    sqlx::query!(
        r#"INSERT INTO entity_access
            (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id)
        VALUES ($1, 'chat', $2, 'team', 'view', $3)"#,
        Uuid::parse_str(&chat().entity_id)?,
        team_id.to_string(),
        project_id,
    )
    .execute(tx.as_mut())
    .await?;

    let facts = load_facts(&mut tx, &entity).await?;
    apply(&mut tx, &command(&facts, None)).await?;
    let remaining = sqlx::query_scalar!(
        r#"SELECT count(*) FROM entity_access
        WHERE granted_from_project_id = $1 AND source_type = 'team'"#,
        project_id,
    )
    .fetch_one(tx.as_mut())
    .await?;
    assert_eq!(remaining, Some(0));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../entity_access/fixtures", scripts("typed_owner_team"))
)]
async fn typed_owner_facts_match_sql_audiences_without_owner_escalation(
    pool: PgPool,
) -> rootcause::Result<()> {
    use macro_user_id::user_id::MacroUserIdStr;
    use permissions_types::share_permission::team_share::TeamSharePolicyError;

    let team = Uuid::parse_str("90000000-0000-0000-0000-000000000011")?;
    let actor = MacroUserIdStr::parse_from_str("macro|typed-owner@example.com")?;
    let mut tx = pool.begin().await?;
    for (suffix, has_team) in [
        (31, true),
        (32, false),
        (33, true),
        (34, true),
        (35, true),
        (36, false),
        (37, false),
    ] {
        for kind in [EntityType::Document, EntityType::Project, EntityType::Chat] {
            let entity = kind.with_entity_string(format!("90000000-0000-0000-0000-{suffix:012}"));
            let facts = load_facts(&mut tx, &entity).await?;
            let expected = has_team.then_some(team);
            assert_eq!(facts.owner_team_id, expected, "{entity:?}");
            let sql_team = sqlx::query_scalar!(
                "SELECT team_id FROM owner_team($1)",
                facts.owner.principal_id()
            )
            .fetch_optional(tx.as_mut())
            .await?
            .flatten();
            assert_eq!(sql_team, facts.owner_team_id, "domain/SQL policy parity");

            let request = TeamShareRequest {
                legacy_enabled: Some(true),
                ..Default::default()
            };
            let authorized =
                authorize_team_share(Some(&actor), &facts, request, TeamShareLevel::Edit);
            if suffix == 31 {
                assert!(authorized?.is_some());
            } else {
                assert_eq!(authorized, Err(TeamSharePolicyError::NotOwner));
            }
            if suffix == 32 {
                assert_eq!(
                    authorize_team_share(
                        facts.owner.as_user(),
                        &facts,
                        request,
                        TeamShareLevel::Edit
                    ),
                    Err(TeamSharePolicyError::MissingTeam)
                );
            }
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn load_facts_rejects_unsupported_entity_type(pool: PgPool) -> rootcause::Result<()> {
    let entity =
        EntityType::User.with_entity_string("20000000-0000-0000-0000-000000000001".to_string());
    let mut tx = pool.begin().await?;
    let error = load_facts(&mut tx, &entity).await.unwrap_err();
    assert_eq!(*error.current_context(), TeamShareError::InvalidEntity);
    Ok(())
}
