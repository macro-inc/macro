//! The computers an operator's `list` matches.

use super::{PgComputerError, PgComputerRepo};
use hosted_runtimes_core::computer_admin::{ComputerQuery, ComputerSearches};
use hosted_runtimes_core::ids::ComputerId;

impl ComputerSearches for PgComputerRepo {
    type Err = PgComputerError;

    async fn search(&self, query: &ComputerQuery) -> Result<Vec<ComputerId>, PgComputerError> {
        // Each filter is skipped when unset. The table holds one row per
        // computer, and the narrow filters are indexed (team, host, agent).
        let ids = sqlx::query_scalar!(
            r#"
            SELECT id
            FROM hosted_runtime
            WHERE ($1::uuid IS NULL OR host_id = $1)
              AND ($2::uuid IS NULL OR team_id = $2)
              AND ($3::text IS NULL OR agent_user_id = $3)
              AND ($4::boolean IS NULL OR (hibernated_at IS NOT NULL) = $4)
            ORDER BY created_at DESC, id DESC
            LIMIT $5
            "#,
            query.host.map(|host| host.into_inner()),
            query.team,
            query.agent.as_ref().map(|agent| agent.as_ref().to_owned()),
            query.hibernated,
            i64::from(query.limit),
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().map(ComputerId::new_from_uuid).collect())
    }
}
