use super::*;
use crate::seed::{SeedChannelOptions, seed_channel};
use macro_db_migrator::MACRO_DB_MIGRATIONS;

type TestResult = Result<(), rootcause::Report>;

const OWNER: &str = "macro|owner@example.com";
const MEMBER: &str = "macro|member@example.com";

async fn channel(pool: &PgPool, channel_type: ChannelType, members: &[&str]) -> Uuid {
    seed_channel(
        pool,
        SeedChannelOptions {
            channel_id: None,
            name: Some("general".to_string()),
            owner_id: OWNER.to_string(),
            org_id: None,
            channel_type,
            participants: members.iter().map(ToString::to_string).collect(),
            team_id: None,
        },
    )
    .await
    .expect("seed channel")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_exists_only_for_written_channels(pool: PgPool) -> TestResult {
    let id = channel(&pool, ChannelType::Public, &[]).await;
    let reads = PgChannelSearch::new(pool);
    assert!(reads.channel_exists(id).await?);
    assert!(!reads.channel_exists(Uuid::nil()).await?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn user_channels_skip_left_channels_newest_first(pool: PgPool) -> TestResult {
    let older = channel(&pool, ChannelType::Public, &[MEMBER]).await;
    let left = channel(&pool, ChannelType::Public, &[MEMBER]).await;
    let newer = channel(&pool, ChannelType::Private, &[MEMBER]).await;
    let _not_joined = channel(&pool, ChannelType::Public, &[]).await;
    sqlx::query("UPDATE comms_channels SET created_at = NOW() - interval '1 day' WHERE id = $1")
        .bind(older)
        .execute(&pool)
        .await?;
    sqlx::query(
        "UPDATE comms_channel_participants SET left_at = NOW() WHERE channel_id = $1 AND user_id = $2",
    )
    .bind(left)
    .bind(MEMBER)
    .execute(&pool)
    .await?;

    let ids = PgChannelSearch::new(pool).user_channel_ids(MEMBER).await?;
    assert_eq!(ids, [newer, older]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn history_info_reads_the_callers_activity(pool: PgPool) -> TestResult {
    let id = channel(&pool, ChannelType::Private, &[MEMBER]).await;
    sqlx::query("UPDATE comms_activity SET viewed_at = NOW() WHERE channel_id = $1")
        .bind(id)
        .execute(&pool)
        .await?;
    let reads = PgChannelSearch::new(pool);

    assert!(reads.channel_history_info(OWNER, &[]).await?.is_empty());

    let owner = reads
        .channel_history_info(OWNER, &[id, Uuid::nil()])
        .await?;
    assert_eq!(owner.len(), 1);
    let info = &owner[&id];
    assert_eq!(info.item_id, id);
    assert_eq!(info.user_id, OWNER);
    assert_eq!(info.channel_type, "private");
    assert!(info.viewed_at.is_some());
    assert!(info.interacted_at.is_none());

    let member = reads.channel_history_info(MEMBER, &[id]).await?;
    assert!(member[&id].viewed_at.is_none());
    Ok(())
}
