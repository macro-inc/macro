//! Bounded, transactional directory-enrichment history fan-out.

use sqlx::PgPool;
use tracing::Instrument;

use crate::domain::{
    enrichment_activity::{EnrichmentActivityStore, EnrichmentBatch, PageDecision, plan_page},
    model::CrmError,
};

/// MacroDB implementation of the enrichment activity storage port.
#[derive(Clone)]
pub struct PgEnrichmentActivity {
    pool: PgPool,
}

impl PgEnrichmentActivity {
    /// Build a worker store over the primary MacroDB pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn storage(error: sqlx::Error) -> CrmError {
    CrmError::StorageLayerError(error.into())
}

impl EnrichmentActivityStore for PgEnrichmentActivity {
    async fn process_next_batch(&self) -> Result<EnrichmentBatch, CrmError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        let job = sqlx::query!(
            r#"WITH ready AS (
                   SELECT id FROM crm_enrichment_activity_outbox
                   WHERE ready_at <= now()
                   ORDER BY ready_at, id LIMIT 1 FOR UPDATE SKIP LOCKED
               )
               UPDATE crm_enrichment_activity_outbox job
               SET ready_at = clock_timestamp() + interval '30 seconds'
               FROM ready WHERE job.id = ready.id
               RETURNING job.id, job.domain, job.occurred_at, job.company_cursor,
                         job.current_company, job.contact_cursor, job.ready_at, job.traceparent"#
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage)?;
        let Some(job) = job else {
            return Ok(EnrichmentBatch::Idle);
        };
        // Commit the retry lease separately. A failed page rolls back its
        // activity/cursor, but cannot repeatedly block every later domain.
        tx.commit().await.map_err(storage)?;
        let span = tracing::info_span!(parent: None, "crm.enrichment_activity.batch",
            job_id = %job.id, companies = tracing::field::Empty, contacts = tracing::field::Empty,
            outcome = tracing::field::Empty, otel.status_code = tracing::field::Empty);
        super::trace_context::adopt_traceparent(job.traceparent.as_deref(), &span);
        let result = async {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        let owned = sqlx::query_scalar!(
            "SELECT id FROM crm_enrichment_activity_outbox WHERE id = $1 AND ready_at = $2 FOR UPDATE",
            job.id,
            job.ready_at,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage)?;
        if owned.is_none() {
            // Another worker recovered an expired lease before we locked it.
            tracing::Span::current().record("outcome", "superseded");
            return Ok(EnrichmentBatch::Progress);
        }

        let company = if job.current_company.is_some() {
            job.current_company
        } else {
            sqlx::query_scalar!(
                r#"SELECT company_id FROM crm_domains
                   WHERE LOWER(domain) = $1 AND company_id > $2
                   ORDER BY company_id LIMIT 1"#,
                job.domain,
                job.company_cursor,
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage)?
        };
        let contacts = if let Some(company) = company {
            sqlx::query_scalar!(
                r#"SELECT id FROM crm_contacts WHERE company_id = $1 AND id > $2
                   ORDER BY id LIMIT 250"#,
                company,
                job.contact_cursor,
            )
            .fetch_all(&mut *tx)
            .await
            .map_err(storage)?
        } else {
            Vec::new()
        };
        let entering = job.current_company.is_none() && company.is_some();
        match plan_page(
            job.id,
            chrono::Utc::now(),
            job.current_company,
            company,
            &contacts,
        ) {
            PageDecision::Completed => {
                sqlx::query!(
                    "DELETE FROM crm_enrichment_activity_outbox WHERE id = $1",
                    job.id
                )
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
            }
            PageDecision::CompanyDone { events, company } => {
                activity::outbound::pg_activity_repo::insert_activities(&mut *tx, &events)
                    .await
                    .map_err(storage)?;
                sqlx::query!(
                    r#"UPDATE crm_enrichment_activity_outbox
                       SET ready_at = now(), company_cursor = $2, current_company = NULL,
                           contact_cursor = '00000000-0000-0000-0000-000000000000'
                       WHERE id = $1"#,
                    job.id,
                    company,
                )
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
            }
            PageDecision::ContactsRemain {
                events,
                company,
                last_contact,
            } => {
                activity::outbound::pg_activity_repo::insert_activities(&mut *tx, &events)
                    .await
                    .map_err(storage)?;
                sqlx::query!(
                    r#"UPDATE crm_enrichment_activity_outbox
                       SET ready_at = now(), current_company = $2, contact_cursor = $3 WHERE id = $1"#,
                    job.id,
                    company,
                    last_contact,
                )
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
            }
        }
        tx.commit().await.map_err(storage)?;
        tracing::Span::current().record("companies", i64::from(entering));
        tracing::Span::current().record("contacts", i64::try_from(contacts.len()).map_err(|e| CrmError::StorageLayerError(e.into()))?);
        tracing::Span::current().record(
            "outcome",
            if company.is_some() {
                "advanced"
            } else {
                "completed"
            },
        );
        Ok(EnrichmentBatch::Progress)
        }.instrument(span.clone()).await;
        if let Err(error) = &result {
            span.record("outcome", "error");
            span.record("otel.status_code", "ERROR");
            tracing::warn!(parent: &span, error = ?error, "CRM enrichment activity failed");
        }
        result
    }
}
