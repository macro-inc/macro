use bot_id::BotId;
use uuid::Uuid;

use super::*;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("teams", "team_grants"))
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
        .delete_team(&cleared_fixture_team(&pool, team_id, bot_ids).await?)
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
    fixtures(path = "../../../fixtures", scripts("teams", "team_grants"))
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

    let cleared = cleared_fixture_team(&pool, team_id, Vec::new()).await?;
    let deleted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        team_repo.delete_team(&cleared),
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

/// Hold `team`'s row as an import write does, in a transaction of its own,
/// returning it with its backend.
async fn hold_team_row(
    pool: &Pool<Postgres>,
    team: Uuid,
) -> anyhow::Result<(sqlx::Transaction<'static, Postgres>, i32)> {
    let mut import = pool.begin().await?;
    sqlx::query!("SELECT id FROM team WHERE id = $1 FOR KEY SHARE", team)
        .fetch_one(&mut *import)
        .await?;
    let pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *import)
        .await?;
    Ok((import, pid))
}

/// Whether the team delete now waits on `holder`'s lock.
async fn delete_waits_on(pool: &Pool<Postgres>, holder: i32) -> anyhow::Result<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM pg_stat_activity
               WHERE datname = current_database() AND wait_event_type = 'Lock'
                 AND query LIKE '%DELETE FROM team%'
                 AND $1 = ANY (pg_blocking_pids(pid))
           ) AS "waiting!""#,
        holder
    )
    .fetch_one(pool)
    .await?)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("teams", "team_grants"))
)]
async fn delete_team_behind_a_rolling_stream_of_import_writes_fails_retryably(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team_repo = TeamRepositoryImpl::new(pool.clone());
    let team_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    // Import writes take turns on the team row: each next one holds it
    // before the last lets go, so the row is never free, and the delete
    // waits on each only briefly, far below the lock timeout.
    let (mut held, mut holder) = hold_team_row(&pool, team_id).await?;
    let started = tokio::time::Instant::now();
    let cleared = cleared_fixture_team(&pool, team_id, Vec::new()).await?;
    let delete = team_repo.delete_team(&cleared);
    let pool_ref = &pool;
    let rotate = async move {
        let pool = pool_ref;
        let mut handoffs = 0_u32;
        loop {
            while !delete_waits_on(pool, holder).await? {
                anyhow::ensure!(
                    started.elapsed() < std::time::Duration::from_secs(60),
                    "the delete stopped waiting on the holder"
                );
            }
            let (next, next_holder) = hold_team_row(pool, team_id).await?;
            held.commit().await?;
            (held, holder) = (next, next_holder);
            handoffs += 1;
            if started.elapsed() > std::time::Duration::from_secs(90) {
                anyhow::bail!("the delete kept waiting through {handoffs} handoffs");
            }
        }
    };
    let deleted = tokio::select! {
        deleted = delete => deleted,
        rotated = rotate => return rotated,
    };
    let elapsed = started.elapsed();

    // Busy from the statement's 30-second deadline, not a single wait's
    // five-second lock timeout.
    assert!(
        matches!(deleted, Err(TeamError::Busy)),
        "a starved delete must fail retryably: {deleted:?}"
    );
    assert!(
        elapsed >= std::time::Duration::from_secs(30)
            && elapsed < std::time::Duration::from_secs(45),
        "the delete gave up after {elapsed:?}"
    );
    let team = sqlx::query_scalar!("SELECT count(*) FROM team WHERE id = $1", team_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(team, Some(1), "a refused delete leaves the team");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("teams", "team_grants"))
)]
async fn delete_team_restores_the_callers_statement_timeout_after_the_delete(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team_id = Uuid::parse_str("11111111-1111-1111-1111-111111111111")?;
    // The statement after the team delete fails unless it runs under the
    // caller's own limit again.
    sqlx::query!(
        r#"CREATE FUNCTION require_caller_timeout() RETURNS trigger LANGUAGE plpgsql AS $$
           BEGIN
               IF current_setting('statement_timeout') <> '77s' THEN
                   RAISE EXCEPTION 'statement_timeout is %', current_setting('statement_timeout');
               END IF;
               RETURN NULL;
           END $$"#
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "CREATE TRIGGER require_caller_timeout BEFORE DELETE ON github_app_installation
         FOR EACH STATEMENT EXECUTE FUNCTION require_caller_timeout()"
    )
    .execute(&pool)
    .await?;
    // A caller whose session set its own limit. `SET ... = DEFAULT` would
    // fall back past it to the server's (a startup option, by contrast,
    // becomes the session's default).
    let session = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|connection, _| {
            Box::pin(async move {
                sqlx::query!("SET statement_timeout = '77s'")
                    .execute(connection)
                    .await?;
                Ok(())
            })
        })
        .connect_with((*pool.connect_options()).clone())
        .await?;
    let team_repo = TeamRepositoryImpl::new(session);

    team_repo
        .delete_team(&cleared_fixture_team(&pool, team_id, Vec::new()).await?)
        .await?;

    let team = sqlx::query_scalar!("SELECT count(*) FROM team WHERE id = $1", team_id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(team, Some(0));
    Ok(())
}
