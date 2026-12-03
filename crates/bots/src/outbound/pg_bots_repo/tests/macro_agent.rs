use super::*;
use crate::domain::models::{MAX_MACRO_AGENT_INSTRUCTIONS_CHARS, UpdateMacroAgentRequest};
use crate::domain::ports::MacroAgentInstructions;

fn macro_instructions(text: &str) -> UpdateMacroAgentRequest {
    UpdateMacroAgentRequest {
        instructions: text.to_string(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_member_sets_and_clears_macros_instructions(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    insert_team_user(&pool, team_id, TEAM_OTHER, "member").await?;
    let service = service(&pool);

    let unset = service.macro_agent(user_id(TEAM_MEMBER)).await?;
    assert_eq!(unset.team_id, Some(team_id));
    assert_eq!(unset.instructions, None);
    assert!(unset.editable);

    // Saving twice keeps one row with the latest text.
    service
        .update_macro_agent(
            user_id(TEAM_MEMBER),
            macro_instructions("Answer in French."),
        )
        .await?;
    let saved = service
        .update_macro_agent(
            user_id(TEAM_MEMBER),
            macro_instructions("Answer in Spanish."),
        )
        .await?;
    assert_eq!(saved.instructions.as_deref(), Some("Answer in Spanish."));
    assert!(saved.updated_at.is_some());

    // A teammate reads them, and so does the runtime for every member.
    let teammate = service.macro_agent(user_id(TEAM_OTHER)).await?;
    assert_eq!(teammate.instructions.as_deref(), Some("Answer in Spanish."));
    let repo = PgBotsRepo::new(pool.clone());
    assert_eq!(
        repo.team_instructions(user_id(TEAM_OTHER))
            .await?
            .as_deref(),
        Some("Answer in Spanish.")
    );
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM team_macro_agent WHERE team_id = $1"#,
        team_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 1);

    // Blank text clears them, and the row goes.
    let cleared = service
        .update_macro_agent(user_id(TEAM_OTHER), macro_instructions("  \n"))
        .await?;
    assert_eq!(cleared.instructions, None);
    assert_eq!(cleared.updated_at, None);
    assert_eq!(repo.team_instructions(user_id(TEAM_MEMBER)).await?, None);
    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM team_macro_agent WHERE team_id = $1"#,
        team_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_user_with_no_team_reads_macro_but_cannot_edit_it(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, USER_OTHER).await?;
    let service = service(&pool);

    let settings = service.macro_agent(user_id(USER_OTHER)).await?;
    assert_eq!(settings.team_id, None);
    assert_eq!(settings.instructions, None);
    assert!(!settings.editable);

    let error = service
        .update_macro_agent(user_id(USER_OTHER), macro_instructions("Be terse."))
        .await
        .expect_err("no team to store them for");
    assert!(matches!(error, BotError::Unauthorized));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn macros_instructions_are_capped_at_twenty_thousand_characters(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);

    // Characters, not bytes: a multi-byte character counts once.
    let longest = "é".repeat(MAX_MACRO_AGENT_INSTRUCTIONS_CHARS);
    let saved = service
        .update_macro_agent(user_id(TEAM_MEMBER), macro_instructions(&longest))
        .await?;
    assert_eq!(saved.instructions.as_deref(), Some(longest.as_str()));

    let too_long = "a".repeat(MAX_MACRO_AGENT_INSTRUCTIONS_CHARS + 1);
    let error = service
        .update_macro_agent(user_id(TEAM_MEMBER), macro_instructions(&too_long))
        .await
        .expect_err("over the cap");
    assert!(matches!(error, BotError::BadRequest(_)));
    let kept = service.macro_agent(user_id(TEAM_MEMBER)).await?;
    assert_eq!(kept.instructions.as_deref(), Some(longest.as_str()));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_former_member_no_longer_reads_the_teams_instructions(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_MEMBER, "member").await?;
    let service = service(&pool);
    service
        .update_macro_agent(user_id(TEAM_MEMBER), macro_instructions("Cite sources."))
        .await?;

    sqlx::query!(
        "DELETE FROM team_user WHERE user_id = $1 AND team_id = $2",
        TEAM_MEMBER,
        team_id
    )
    .execute(&pool)
    .await?;

    let repo = PgBotsRepo::new(pool.clone());
    assert_eq!(repo.team_instructions(user_id(TEAM_MEMBER)).await?, None);
    let settings = service.macro_agent(user_id(TEAM_MEMBER)).await?;
    assert_eq!(settings.team_id, None);
    assert!(!settings.editable);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_team_deletes_its_macro_instructions(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    service(&pool)
        .update_macro_agent(user_id(TEAM_OWNER), macro_instructions("Cite sources."))
        .await?;

    sqlx::query!("DELETE FROM team_user WHERE team_id = $1", team_id)
        .execute(&pool)
        .await?;
    sqlx::query!("DELETE FROM team WHERE id = $1", team_id)
        .execute(&pool)
        .await?;

    let rows = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM team_macro_agent WHERE team_id = $1"#,
        team_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_macro_agents_can_never_be_deleted(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_team_user(&pool, team_id, TEAM_OWNER, "owner").await?;
    let service = service(&pool);

    for bot in [bot_id::MACRO_AI_BOT_ID, bot_id::MACRO_NEW_BOT_ID] {
        let error = service
            .delete_bot(user_id(TEAM_OWNER), bot)
            .await
            .expect_err("Macro is a system bot");
        assert!(matches!(error, BotError::Unauthorized), "{bot}: {error}");
    }
    Ok(())
}
