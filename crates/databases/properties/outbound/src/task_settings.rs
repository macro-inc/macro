//! PostgreSQL repository for personal and team task completion settings.

use entity_access_core::models::TeamRole as DomainTeamRole;
use properties_core::task_settings::{
    TaskSettingsError, TaskSettingsFacts, TaskSettingsRepository, TaskSettingsScope,
};
use sqlx::{PgConnection, PgPool};
use team_types::TeamRole;
use uuid::Uuid;

/// Stores completion settings on the existing user and team records.
#[derive(Clone)]
pub struct PgTaskSettingsRepository {
    pool: PgPool,
}

impl PgTaskSettingsRepository {
    /// Use the application's primary database pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Persist a setting in the caller's transaction without committing it.
    /// The caller supplies SERIALIZABLE isolation, statement and lock timeouts, and
    /// domain and program authorization. SQL rechecks membership and role.
    pub fn update_in_transaction<'a>(
        tx: &'a mut PgConnection,
        user: &'a str,
        scope: TaskSettingsScope,
        team_id: Option<Uuid>,
        enabled: bool,
    ) -> impl Future<Output = Result<bool, sqlx::Error>> + Send + 'a {
        Self::update_in_transaction_inner(tx, user, scope, team_id, enabled)
    }

    async fn update_in_transaction_inner(
        tx: &mut PgConnection,
        user: &str,
        scope: TaskSettingsScope,
        team_id: Option<Uuid>,
        enabled: bool,
    ) -> Result<bool, sqlx::Error> {
        let changed = match (scope, team_id) {
            (TaskSettingsScope::Team, Some(team_id)) => sqlx::query!(
                r#"
                        UPDATE team t SET prevent_completing_blocked_tasks = $3
                        WHERE t.id = $2
                          AND t.id = (SELECT tu.team_id FROM team_user tu
                                      WHERE tu.user_id = $1)
                          AND (t.owner_id = $1 OR EXISTS (
                              SELECT 1 FROM team_user tu WHERE tu.user_id = $1 AND tu.team_id = t.id
                              AND tu.team_role IN ('owner', 'admin')))
                    "#,
                user,
                team_id,
                enabled
            )
            .execute(&mut *tx)
            .await?
            .rows_affected(),
            (TaskSettingsScope::Personal, None) => sqlx::query!(
                r#"
                        UPDATE "User" u SET prevent_completing_blocked_tasks = $2
                        WHERE u.id = $1
                    "#,
                user,
                enabled
            )
            .execute(&mut *tx)
            .await?
            .rows_affected(),
            _ => 0,
        };
        Ok(changed == 1)
    }
}

impl TaskSettingsRepository for PgTaskSettingsRepository {
    #[tracing::instrument(name = "tasks.settings.resolve", skip_all, err)]
    async fn load(&self, user: &str) -> anyhow::Result<Option<TaskSettingsFacts>> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await?;
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *transaction)
            .await?;
        // Only actual membership selects a current team; ownership alone does not.
        let row = sqlx::query!(
            r#"
            SELECT u.prevent_completing_blocked_tasks AS "personal_enabled!",
                   t.prevent_completing_blocked_tasks AS "team_enabled?",
                   t.id AS "team_id?", t.name AS "team_name?",
                   CASE WHEN t.owner_id = $1 THEN 'owner'::team_role
                        ELSE membership.team_role
                   END AS "role: TeamRole"
            FROM "User" u
            LEFT JOIN team_user membership ON membership.user_id = u.id
            LEFT JOIN team t ON t.id = membership.team_id
            WHERE u.id = $1
            "#,
            user
        )
        .fetch_optional(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(row.map(|row| TaskSettingsFacts {
            personal_enabled: row.personal_enabled,
            team_enabled: row.team_enabled,
            team_id: row.team_id,
            team_name: row.team_name,
            role: row.role.map(|role| match role {
                TeamRole::Member => DomainTeamRole::Member,
                TeamRole::Admin => DomainTeamRole::Admin,
                TeamRole::Owner => DomainTeamRole::Owner,
            }),
        }))
    }

    #[tracing::instrument(name = "tasks.settings.persist", skip_all, err)]
    async fn update(
        &self,
        user: &str,
        scope: TaskSettingsScope,
        team_id: Option<Uuid>,
        enabled: bool,
    ) -> Result<bool, TaskSettingsError> {
        // Serializable predicate reads detect membership changes during team writes.
        let result: Result<bool, sqlx::Error> = async {
            let mut transaction = self.pool.begin().await?;
            sqlx::query!("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
                .execute(&mut *transaction)
                .await?;
            sqlx::query!("SET LOCAL statement_timeout = '5s'")
                .execute(&mut *transaction)
                .await?;
            sqlx::query!("SET LOCAL lock_timeout = '2s'")
                .execute(&mut *transaction)
                .await?;
            let changed =
                Self::update_in_transaction(&mut transaction, user, scope, team_id, enabled)
                    .await?;
            transaction.commit().await?;
            Ok(changed)
        }
        .await;
        result.map_err(|error| {
            if error
                .as_database_error()
                .and_then(|error| error.code())
                .as_deref()
                == Some("40001")
            {
                TaskSettingsError::Conflict
            } else {
                TaskSettingsError::Storage(error.into())
            }
        })
    }
}
