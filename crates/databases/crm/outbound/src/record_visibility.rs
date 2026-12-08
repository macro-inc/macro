//! Primary-backed record visibility facts and remote rollout.

use crm_core::{
    model::CrmError,
    record_visibility::{
        PRIVATE_RECORDS_FLAG, PrivateRecordsGate, RecordVisibilityFacts, RecordVisibilityRepository,
    },
};
use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

/// Internal rollout is configured in PostHog; there is no local allow override.
pub struct FlaggedPrivateRecords<F>(pub F);

impl<F: FeatureFlags + Send + Sync> PrivateRecordsGate for FlaggedPrivateRecords<F> {
    #[tracing::instrument(name = "crm.private_records.availability", skip_all)]
    async fn enabled_for(&self, actor: MacroUserIdStr<'_>) -> bool {
        match self.0.load(&actor).await {
            Ok(flags) => flags.is_enabled(PRIVATE_RECORDS_FLAG),
            Err(error) => {
                tracing::warn!(error = ?error, "failed to load private CRM records flag");
                false
            }
        }
    }
}

/// Always compose with the primary pool: replica lag cannot authorize privacy.
pub struct PgRecordVisibility {
    pool: PgPool,
}

impl PgRecordVisibility {
    /// Build the adapter from the service's primary database pool.
    pub fn new(primary: PgPool) -> Self {
        Self { pool: primary }
    }
}

impl RecordVisibilityRepository for PgRecordVisibility {
    #[tracing::instrument(name = "crm.company_visibility.facts", skip_all, fields(company_id = %company), err)]
    async fn company_visibility(
        &self,
        team: Uuid,
        company: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let facts = sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/company.sql",
            company,
            actor,
            team
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(facts)
    }

    #[tracing::instrument(name = "crm.contact_visibility.facts", skip_all, fields(contact_id = %contact), err)]
    async fn contact_visibility(
        &self,
        team: Uuid,
        contact: Uuid,
        actor: &str,
    ) -> Result<Option<RecordVisibilityFacts>, CrmError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        let facts = sqlx::query_file_as!(
            RecordVisibilityFacts,
            "src/record_visibility/contact.sql",
            contact,
            actor,
            team
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        tx.commit()
            .await
            .map_err(|e| CrmError::StorageLayerError(e.into()))?;
        Ok(facts)
    }
}
