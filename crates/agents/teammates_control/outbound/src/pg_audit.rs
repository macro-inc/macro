//! [`AdminAudit`] over MacroDB's `teammates_admin_audit`, insert only.

use sqlx::PgPool;
use uuid::Uuid;

use teammates_control_core::{AdminAudit, AuditRecord};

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
}
