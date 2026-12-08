//! Postgres store of email backfill jobs (`email_backfill_jobs`) and their
//! initialization and completion outboxes.
#![deny(missing_docs)]

mod get;
mod insert;
mod update;

use email_backfill_core::{
    BackfillJobStore, CompletionAttempt, InitLeaseAttempt, InitRenewalAttempt,
};
use email_types::service::backfill::{BackfillJob, BackfillJobStatus};
use sqlx::PgPool;
use uuid::Uuid;

/// A backfill store failure.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The query failed.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// A write that must change a job found none.
    #[error("No backfill job found with ID: {0}")]
    JobNotFound(Uuid),
    /// Retiring completion effects found no pending row under the caller's lease.
    #[error("no pending completion effects for backfill job {0}")]
    NoPendingCompletionEffects(Uuid),
    /// A stored status this build does not know.
    #[error("unknown backfill job status {0}")]
    UnknownStatus(String),
}

/// Backfill jobs in MacroDB.
#[derive(Clone, Debug)]
pub struct PgBackfillJobStore {
    pool: PgPool,
}

impl PgBackfillJobStore {
    /// A store over the primary pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl BackfillJobStore for PgBackfillJobStore {
    type Err = Error;

    async fn get_backfill_job(&self, job_id: Uuid) -> Result<Option<BackfillJob>, Error> {
        get::get_backfill_job(&self.pool, job_id).await
    }

    async fn get_backfill_job_with_link_id(
        &self,
        job_id: Uuid,
        link_id: Uuid,
    ) -> Result<Option<BackfillJob>, Error> {
        get::get_backfill_job_with_link_id(&self.pool, job_id, link_id).await
    }

    async fn get_active_backfill_job(&self, link_id: Uuid) -> Result<Option<BackfillJob>, Error> {
        get::get_active_backfill_job(&self.pool, link_id).await
    }

    async fn get_all_jobs_by_fusionauth_user_id(
        &self,
        fusionauth_user_id: &str,
    ) -> Result<Vec<BackfillJob>, Error> {
        get::get_all_jobs_by_fusionauth_user_id(&self.pool, fusionauth_user_id).await
    }

    async fn create_backfill_job(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
        num_threads: Option<i32>,
        is_recovery: bool,
    ) -> Result<Option<BackfillJob>, Error> {
        insert::create_backfill_job(
            &self.pool,
            link_id,
            fusionauth_user_id,
            num_threads,
            is_recovery,
        )
        .await
    }

    async fn update_backfill_job_status(
        &self,
        job_id: Uuid,
        status: BackfillJobStatus,
    ) -> Result<(), Error> {
        update::update_backfill_job_status(&self.pool, job_id, status).await
    }

    async fn claim_init_lease(&self, job_id: Uuid) -> Result<InitLeaseAttempt, Error> {
        update::claim_init_lease(&self.pool, job_id).await
    }

    async fn renew_init_lease(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> Result<InitRenewalAttempt, Error> {
        update::renew_init_lease(&self.pool, job_id, lease_token).await
    }

    async fn release_init_lease(&self, job_id: Uuid, lease_token: Uuid) -> Result<bool, Error> {
        update::release_init_lease(&self.pool, job_id, lease_token).await
    }

    async fn finalize_initialization(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> Result<bool, Error> {
        update::finalize_initialization(&self.pool, job_id, lease_token).await
    }

    async fn fail_backfill_job(&self, job_id: Uuid) -> Result<bool, Error> {
        update::fail_backfill_job(&self.pool, job_id).await
    }

    async fn complete_backfill_job(
        &self,
        job_id: Uuid,
        init_lease_token: Option<Uuid>,
    ) -> Result<CompletionAttempt, Error> {
        update::complete_backfill_job(&self.pool, job_id, init_lease_token).await
    }

    async fn completion_effects_pending(&self, job_id: Uuid) -> Result<bool, Error> {
        update::completion_effects_pending(&self.pool, job_id).await
    }

    async fn claim_completion_effects(&self, job_id: Uuid) -> Result<Option<Uuid>, Error> {
        update::claim_completion_effects(&self.pool, job_id).await
    }

    async fn renew_completion_effects(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> Result<bool, Error> {
        update::renew_completion_effects(&self.pool, job_id, lease_token).await
    }

    async fn release_completion_effects(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> Result<bool, Error> {
        update::release_completion_effects(&self.pool, job_id, lease_token).await
    }

    async fn mark_completion_effects_complete(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> Result<(), Error> {
        update::mark_completion_effects_complete(&self.pool, job_id, lease_token).await
    }

    async fn cancel_active_jobs_by_link_id(&self, link_id: Uuid) -> Result<usize, Error> {
        update::cancel_active_jobs_by_link_id(&self.pool, link_id).await
    }

    async fn update_job_total_threads(&self, job_id: Uuid, num_threads: i32) -> Result<(), Error> {
        update::update_job_total_threads(&self.pool, job_id, num_threads).await
    }

    async fn update_job_threads_retrieved_count(
        &self,
        job_id: Uuid,
        num_threads: i32,
    ) -> Result<(), Error> {
        update::update_job_threads_retrieved_count(&self.pool, job_id, num_threads).await
    }
}
