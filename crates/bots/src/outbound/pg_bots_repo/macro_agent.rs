//! A team's default instructions for the built-in Macro agent
//! (`team_macro_agent`), and the trusted read the runtime makes each turn.

use super::PgBotsRepo;
use crate::domain::models::{TeamMacroAgent, TeamMacroAgentInstructions};
use crate::domain::ports::MacroAgentInstructions;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

impl PgBotsRepo {
    /// The user's team (`team_user` holds one row per user) and its Macro
    /// instructions. Both lookups are primary-key probes.
    pub(super) async fn macro_agent_for_user_inner(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<TeamMacroAgent>, sqlx::Error> {
        let row = sqlx::query!(
            r#"
            SELECT
                tu.team_id,
                m.instructions AS "instructions?",
                m.updated_at AS "updated_at?"
            FROM team_user tu
            LEFT JOIN team_macro_agent m ON m.team_id = tu.team_id
            WHERE tu.user_id = $1
            "#,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|row| TeamMacroAgent {
            team_id: row.team_id,
            instructions: row
                .instructions
                .zip(row.updated_at)
                .map(|(instructions, updated_at)| TeamMacroAgentInstructions {
                    instructions,
                    updated_at,
                }),
        }))
    }

    /// Upsert, or delete for `None`; either is safe to repeat.
    pub(super) async fn set_macro_agent_instructions_inner(
        &self,
        team_id: Uuid,
        instructions: Option<String>,
    ) -> Result<TeamMacroAgent, sqlx::Error> {
        let Some(instructions) = instructions else {
            sqlx::query!("DELETE FROM team_macro_agent WHERE team_id = $1", team_id)
                .execute(&self.pool)
                .await?;
            return Ok(TeamMacroAgent {
                team_id,
                instructions: None,
            });
        };

        let stored = sqlx::query!(
            r#"
            INSERT INTO team_macro_agent (team_id, instructions, updated_at)
            VALUES ($1, $2, now())
            ON CONFLICT (team_id) DO UPDATE
            SET instructions = EXCLUDED.instructions, updated_at = EXCLUDED.updated_at
            RETURNING instructions, updated_at
            "#,
            team_id,
            instructions,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(TeamMacroAgent {
            team_id,
            instructions: Some(TeamMacroAgentInstructions {
                instructions: stored.instructions,
                updated_at: stored.updated_at,
            }),
        })
    }
}

impl MacroAgentInstructions for PgBotsRepo {
    type Err = sqlx::Error;

    async fn team_instructions(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> Result<Option<String>, Self::Err> {
        Ok(self
            .macro_agent_for_user_inner(&user)
            .await?
            .and_then(|team| team.instructions)
            .map(|stored| stored.instructions))
    }
}
