//! [`TaskTeammates`] over Postgres: a task's Assignees (read only, as the
//! discussion context reads them) and `team_agents`.

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use system_properties_core::model::SystemPropertyKey;
use team_agents_core::tasks_changed::{TaskChange, TaskTeammate, TaskTeammates};

/// [`TaskTeammates`] over the entity properties and team agent tables.
#[derive(Clone)]
pub(crate) struct PgTaskTeammates {
    pool: PgPool,
}

impl PgTaskTeammates {
    /// Read from `pool`.
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl TaskTeammates for PgTaskTeammates {
    type Err = sqlx::Error;

    #[tracing::instrument(name = "team_agent.task_teammates", skip_all, err)]
    async fn teammates(&self, change: &TaskChange) -> Result<Vec<TaskTeammate>, sqlx::Error> {
        // Starts from the change's named users and the task's one Assignees
        // row (its unique key), so it reads only those rows however many
        // teammates there are.
        let rows = sqlx::query!(
            r#"
            SELECT ta.user_id AS "user_id!", ta.team_id AS "team_id!"
            FROM (
                SELECT unnest($1::text[]) AS user_id
                UNION
                SELECT reference->>'entity_id'
                FROM entity_properties ep
                CROSS JOIN LATERAL jsonb_array_elements(ep.values->'value') reference
                WHERE ep.entity_id = $2
                  AND ep.entity_type = 'TASK'
                  AND ep.property_definition_id = $3
                  AND ep.values->>'type' = 'EntityReference'
                  AND reference->>'entity_type' = 'USER'
            ) assigned
            JOIN team_agents ta ON ta.user_id = assigned.user_id
            "#,
            &change.named_users,
            change.task_id,
            SystemPropertyKey::Assignees.uuid(),
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let Ok(agent) = MacroUserIdStr::try_from(row.user_id) else {
                    tracing::warn!("a team agent's user id is not a Macro user id; not pushed");
                    return None;
                };
                Some(TaskTeammate {
                    agent,
                    team_id: row.team_id,
                })
            })
            .collect())
    }
}
