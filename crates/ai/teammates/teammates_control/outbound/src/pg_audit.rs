//! [`AdminAudit`] over MacroDB's `teammates_admin_audit`, insert only.

use sqlx::PgPool;
use uuid::Uuid;

use teammates_control_core::{Actor, AdminAudit, AuditRecord, AuditedRequest};

#[cfg(test)]
mod test;

/// The audit log in MacroDB.
#[derive(Clone)]
pub struct PgAdminAudit {
    pool: PgPool,
}

impl PgAdminAudit {
    /// The audit log in `pool`'s database.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl AdminAudit for PgAdminAudit {
    type Err = sqlx::Error;

    async fn record(&self, record: AuditRecord) -> Result<(), sqlx::Error> {
        let id = Uuid::now_v7();
        match record {
            AuditRecord::Requested {
                command_id,
                actor,
                area,
                command,
                target,
                reason,
                dry_run,
            } => {
                let run_id = actor.run_id().and_then(|run| i64::try_from(run).ok());
                sqlx::query!(
                    r#"
                    INSERT INTO teammates_admin_audit
                        (id, command_id, phase, actor, github_run_id, area, command, target,
                         reason, dry_run)
                    VALUES ($1, $2, 'requested', $3, $4, $5, $6, $7, $8, $9)
                    "#,
                    id,
                    command_id,
                    actor.kind(),
                    run_id,
                    area,
                    command,
                    target,
                    reason,
                    dry_run,
                )
                .execute(&self.pool)
                .await?;
            }
            AuditRecord::Finished {
                command_id,
                outcome,
            } => {
                sqlx::query!(
                    r#"
                    INSERT INTO teammates_admin_audit (id, command_id, phase, outcome)
                    VALUES ($1, $2, 'finished', $3)
                    "#,
                    id,
                    command_id,
                    outcome,
                )
                .execute(&self.pool)
                .await?;
            }
        }
        Ok(())
    }

    async fn first_done(
        &self,
        area: &'static str,
        command: &'static str,
        target: &str,
    ) -> Result<Option<AuditedRequest>, sqlx::Error> {
        // The log is small (operator commands), so it has no index beyond
        // its key.
        let Some(row) = sqlx::query!(
            r#"
            SELECT requested.actor AS "actor!", requested.github_run_id, requested.reason,
                   requested.at
            FROM teammates_admin_audit requested
            JOIN teammates_admin_audit finished
              ON finished.command_id = requested.command_id
             AND finished.phase = 'finished' AND finished.outcome = 'ok'
            WHERE requested.phase = 'requested' AND requested.area = $1
              AND requested.command = $2 AND requested.target = $3
            ORDER BY requested.id
            LIMIT 1
            "#,
            area,
            command,
            target,
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let actor = match (row.actor.as_str(), row.github_run_id) {
            ("operator", None) => Actor::Operator,
            ("githubRun", Some(run_id)) => Actor::GithubRun {
                run_id: u64::try_from(run_id)
                    .map_err(|_| sqlx::Error::Decode("invalid GitHub run id".into()))?,
            },
            _ => return Err(sqlx::Error::Decode("invalid audit actor".into())),
        };
        Ok(Some(AuditedRequest {
            actor,
            reason: row.reason,
            at: row.at,
        }))
    }
}
