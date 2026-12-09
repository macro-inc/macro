use super::*;

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../../fixtures",
        scripts("email_crm_selected", "email_crm_long_selected_thread")
    )
)]
async fn a_late_blocked_participant_overrides_an_early_inclusion(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO crm_email_rule_addresses (team_id, user_id, revision, address) VALUES ($1, $2, 1, 'selected@client.example')",
        S_TEAM, S_USER,
    )
    .execute(&pool)
    .await?;
    parity(&pool, true).await?;
    sqlx::query!(
        "INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, 'private.example')",
        S_TEAM, S_USER,
    )
    .execute(&pool)
    .await?;
    parity(&pool, false).await?;
    assert_eq!(
        selected_page(&pool, Some(TeamReadTuning::DEFAULT)).await?,
        vec![S_COPY],
        "the eligible teammate copy survives the excluded preferred copy"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../../../../fixtures",
        scripts("email_crm_selected")
    )
)]
async fn private_records_veto_all_and_selected_team_pages(
    pool: sqlx::PgPool,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO crm_email_rule_threads (team_id, user_id, revision, thread_id) VALUES ($1, $2, 1, $3)",
        S_TEAM, S_USER, S_THREAD,
    ).execute(&pool).await?;
    for selected in [true, false] {
        if !selected {
            sqlx::query!(
                "UPDATE crm_email_consent SET mode = 'all', enabled = TRUE, selected_enabled = FALSE, active_rule_revision = NULL WHERE team_id = $1 AND user_id = $2",
                S_TEAM, S_USER,
            ).execute(&pool).await?;
        }
        parity(&pool, true).await?;
        for role in ["member", "admin", "owner"] {
            sqlx::query!("UPDATE team_user SET team_role = $3::text::team_role WHERE team_id = $1 AND user_id = $2", S_TEAM, S_USER, role)
                .execute(&pool).await?;
            sqlx::query!(
                "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
                S_CONTACT,
                S_USER
            )
            .execute(&pool)
            .await?;
            parity(&pool, false).await?;
            for tuning in [Some(TeamReadTuning::DEFAULT), None] {
                assert!(
                    selected_page(&pool, tuning).await?.is_empty(),
                    "no mailbox copy may escape private-person withholding"
                );
            }
            sqlx::query!(
                "UPDATE crm_contacts SET visibility = 'team', user_id = NULL WHERE id = $1",
                S_CONTACT
            )
            .execute(&pool)
            .await?;
            sqlx::query!(
                "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
                S_COMPANY,
                S_USER
            )
            .execute(&pool)
            .await?;
            parity(&pool, false).await?;
            for tuning in [Some(TeamReadTuning::DEFAULT), None] {
                assert!(
                    selected_page(&pool, tuning).await?.is_empty(),
                    "no mailbox copy may escape private-company withholding"
                );
            }
            sqlx::query!(
                "UPDATE crm_companies SET visibility = 'team', user_id = NULL WHERE id = $1",
                S_COMPANY
            )
            .execute(&pool)
            .await?;
        }
        parity(&pool, true).await?;
    }
    Ok(())
}
