//! Which agents may go in a task's or project's Agent field.

use super::*;
use crate::outbound::agent_eligibility::BotRepoAgentEligibility;
use properties::{AgentEligibility, AgentEligibilityVerdict};

async fn verdict(
    pool: &PgPool,
    setter: Option<&str>,
    agent: BotId,
) -> anyhow::Result<AgentEligibilityVerdict> {
    let setter = setter.map(user_id);
    BotRepoAgentEligibility::new(PgBotsRepo::new(pool.clone()))
        .eligibility(setter.as_ref(), agent)
        .await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_agents_are_their_owners_and_deleted_ones_nobodys(
    pool: PgPool,
) -> anyhow::Result<()> {
    let service = service(&pool);
    let agent = service
        .create_agent(
            user_id(USER_OWNER),
            create_agent_req("field-private", AgentChannelScope::All),
        )
        .await?;
    assert_eq!(
        verdict(&pool, Some(USER_OWNER), agent.bot.id).await?,
        AgentEligibilityVerdict::Eligible
    );
    assert_eq!(
        verdict(&pool, Some(USER_OTHER), agent.bot.id).await?,
        AgentEligibilityVerdict::NotYours
    );
    // An internal write only needs a runnable agent.
    assert_eq!(
        verdict(&pool, None, agent.bot.id).await?,
        AgentEligibilityVerdict::Eligible
    );

    service
        .delete_bot(user_id(USER_OWNER), agent.bot.id)
        .await?;
    assert_eq!(
        verdict(&pool, Some(USER_OWNER), agent.bot.id).await?,
        AgentEligibilityVerdict::Unavailable
    );
    assert_eq!(
        verdict(&pool, None, agent.bot.id).await?,
        AgentEligibilityVerdict::Unavailable
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_agents_are_their_members(pool: PgPool) -> anyhow::Result<()> {
    let team_id = macro_uuid::generate_uuid_v7();
    insert_team_user(&pool, team_id, TEAM_ADMIN, "admin").await?;
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let mut request = create_agent_req("field-team", AgentChannelScope::All);
    request.team_id = Some(team_id);
    let agent = service(&pool)
        .create_agent(user_id(TEAM_ADMIN), request)
        .await?;

    assert_eq!(
        verdict(&pool, Some(TEAM_MEMBER), agent.bot.id).await?,
        AgentEligibilityVerdict::Eligible
    );
    assert_eq!(
        verdict(&pool, Some(TEAM_OTHER), agent.bot.id).await?,
        AgentEligibilityVerdict::NotYours
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bots_without_an_agent_are_not_agents(pool: PgPool) -> anyhow::Result<()> {
    let webhook = service(&pool)
        .create_bot(user_id(USER_OWNER), create_req("field-webhook"))
        .await?;
    assert_eq!(
        verdict(&pool, Some(USER_OWNER), webhook.id).await?,
        AgentEligibilityVerdict::NotAnAgent
    );
    // Classic Macro answers inline without a session, and Macro System
    // opens none: neither can work on a task.
    for system in [bot_id::MACRO_AI_BOT_ID, bot_id::MACRO_SYSTEM_BOT_ID] {
        assert_eq!(
            verdict(&pool, Some(USER_OWNER), system).await?,
            AgentEligibilityVerdict::NotAnAgent
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn runnable_system_agents_are_everyones(pool: PgPool) -> anyhow::Result<()> {
    for system in [bot_id::MACRO_NEW_BOT_ID, bot_id::MACRO_CODER_BOT_ID] {
        assert_eq!(
            verdict(&pool, Some(USER_OTHER), system).await?,
            AgentEligibilityVerdict::Eligible
        );
    }
    assert_eq!(
        verdict(
            &pool,
            Some(USER_OWNER),
            BotId::new_from_uuid(Uuid::now_v7())
        )
        .await?,
        AgentEligibilityVerdict::Unavailable
    );
    Ok(())
}
