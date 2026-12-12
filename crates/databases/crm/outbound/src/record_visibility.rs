//! The private-records rollout gate and the team's visibility revision.

use crm_core::{
    model::CrmError,
    record_visibility::{PRIVATE_RECORDS_FLAG, PrivateRecordsGate},
};
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// How many times one request reads the flag before its answer is unknown.
/// Each read is bounded by the adapter's timeout.
const ATTEMPTS: u32 = 2;

/// Internal rollout is configured in PostHog; there is no local allow override.
pub struct FlaggedPrivateRecords<F>(pub F);

impl<F> std::fmt::Debug for FlaggedPrivateRecords<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FlaggedPrivateRecords")
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl<F: FeatureFlags + Send + Sync> PrivateRecordsGate for FlaggedPrivateRecords<F> {
    #[tracing::instrument(
        name = "crm.private_records.availability",
        skip_all,
        fields(
            feature_flag.key = PRIVATE_RECORDS_FLAG.key(),
            outcome = tracing::field::Empty,
            attempts = tracing::field::Empty,
        )
    )]
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        let mut attempt = 0;
        let enabled = loop {
            attempt += 1;
            match self.0.load(&actor).await {
                Ok(flags) => break Ok(flags.is_enabled(PRIVATE_RECORDS_FLAG)),
                Err(error) if attempt < ATTEMPTS => {
                    tracing::warn!(error = ?error, attempt, "failed to load private CRM records flag; retrying");
                }
                // An unread flag is not an off one: the caller tries again.
                Err(error) => {
                    tracing::warn!(error = ?error, attempt, "failed to load private CRM records flag");
                    break Err(CrmError::PrivateRecordsAvailabilityUnknown);
                }
            }
        };

        let outcome = match enabled {
            Ok(true) => "on",
            Ok(false) => "off",
            Err(_) => "unknown",
        };
        let span = tracing::Span::current();
        span.record("outcome", outcome);
        span.record("attempts", attempt);
        enabled
    }
}

/// Increment `team_crm_settings.visibility_revision` in the caller's
/// transaction whenever a record loses team visibility (made private or moved
/// under a private parent), without touching the retired `crm_enabled` column.
/// The actor keeps the record, so the advance is also counted as theirs and
/// left out of the revision they are shown.
pub async fn advance_team_visibility_revision(
    conn: &mut sqlx::PgConnection,
    team_id: Uuid,
    actor: Option<&str>,
) -> Result<u64, CrmError> {
    let revision = sqlx::query_scalar!(
        r#"
        INSERT INTO team_crm_settings (team_id, visibility_revision)
        VALUES ($1, 1)
        ON CONFLICT (team_id) DO UPDATE
        SET visibility_revision = team_crm_settings.visibility_revision + 1,
            updated_at = now()
        RETURNING visibility_revision
        "#,
        team_id,
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| CrmError::StorageLayerError(e.into()))?;
    // A member's row is held while they leave the team, and that removal can
    // wait on rows this change already holds: skip the count instead, so their
    // cache retires once as a teammate's would.
    if let Some(actor) = actor {
        sqlx::query!(
            r#"
            UPDATE team_user
            SET crm_own_visibility_advances = crm_own_visibility_advances + 1
            WHERE (team_id, user_id) = (
                SELECT team_id, user_id FROM team_user
                WHERE team_id = $1 AND user_id = $2
                FOR NO KEY UPDATE SKIP LOCKED
            )
            "#,
            team_id,
            actor,
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
    }
    Ok(u64::try_from(revision).unwrap_or(0))
}
