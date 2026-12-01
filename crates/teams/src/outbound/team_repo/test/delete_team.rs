use bot_id::BotId;
use uuid::Uuid;

use super::*;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("teams", "team_grants"))
)]
async fn delete_team_sweeps_the_grants_of_the_team_and_its_bots_only(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team_repo = TeamRepositoryImpl::new(pool.clone());
    let team_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    let bot_ids = vec![
        BotId::parse_uuid_str("60000000-0000-0000-0000-000000000001")?,
        BotId::parse_uuid_str("60000000-0000-0000-0000-000000000002")?,
    ];

    team_repo
        .delete_team(&ClearedTeam::assume_cleared(team_id, bot_ids))
        .await?;

    let remaining = sqlx::query!(
        r#"SELECT source_id, source_type AS "source_type: EntityAccessSourceType"
           FROM entity_access ORDER BY id"#
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|row| (row.source_id, row.source_type))
    .collect::<Vec<_>>();

    assert_eq!(
        remaining,
        vec![
            (
                "bot|60000000-0000-0000-0000-000000000003".to_owned(),
                EntityAccessSourceType::Bot
            ),
            (
                "22222222-2222-2222-2222-222222222222".to_owned(),
                EntityAccessSourceType::Team
            ),
            (
                "macro|user@user.com".to_owned(),
                EntityAccessSourceType::User
            ),
        ]
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("teams", "team_grants"))
)]
async fn delete_team_held_by_an_import_write_fails_retryably(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team_repo = TeamRepositoryImpl::new(pool.clone());
    let team_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    // A CRM import write holds the team row, as it does for its whole
    // transaction.
    let mut import = pool.begin().await?;
    sqlx::query!("SELECT id FROM team WHERE id = $1 FOR KEY SHARE", team_id)
        .fetch_one(&mut *import)
        .await?;

    let deleted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        team_repo.delete_team(&ClearedTeam::assume_cleared(team_id, Vec::new())),
    )
    .await
    .expect("the delete waited instead of giving up");
    assert!(
        matches!(deleted, Err(TeamError::Busy)),
        "a held team must fail the delete retryably: {deleted:?}"
    );
    import.commit().await?;

    let team = sqlx::query_scalar!("SELECT count(*) FROM team WHERE id = $1", team_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(team, Some(1), "a refused delete leaves the team");
    Ok(())
}
