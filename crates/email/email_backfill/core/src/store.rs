//! The store of backfill jobs, their initialization and completion outboxes.

use crate::lease::{CompletionAttempt, InitLeaseAttempt, InitRenewalAttempt};
use email_types::service::backfill::{BackfillJob, BackfillJobStatus};
use std::future::Future;
use uuid::Uuid;

/// Backfill job rows and the fenced writes that move a job through its
/// lifecycle. Leases last two minutes; every lease write is fenced by its token.
pub trait BackfillJobStore: Send + Sync {
    /// Storage failure, or a write that found no job to change.
    type Err: std::error::Error + Send + Sync + 'static;

    /// One job by id.
    fn get_backfill_job(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<Option<BackfillJob>, Self::Err>> + Send;

    /// One job by id, only when it belongs to the inbox.
    fn get_backfill_job_with_link_id(
        &self,
        job_id: Uuid,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Option<BackfillJob>, Self::Err>> + Send;

    /// The inbox's active (`Init` or `InProgress`) job.
    fn get_active_backfill_job(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Option<BackfillJob>, Self::Err>> + Send;

    /// The user's 100 newest jobs across every inbox and status, newest first.
    fn get_all_jobs_by_fusionauth_user_id(
        &self,
        fusionauth_user_id: &str,
    ) -> impl Future<Output = Result<Vec<BackfillJob>, Self::Err>> + Send;

    /// Create an `Init` job, or nothing when the inbox already has an active one.
    /// `is_recovery` marks stale-cursor recovery jobs.
    fn create_backfill_job(
        &self,
        link_id: Uuid,
        fusionauth_user_id: &str,
        num_threads: Option<i32>,
        is_recovery: bool,
    ) -> impl Future<Output = Result<Option<BackfillJob>, Self::Err>> + Send;

    /// Set a job's status; fails when the job does not exist.
    fn update_backfill_job_status(
        &self,
        job_id: Uuid,
        status: BackfillJobStatus,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Claim initialization, reclaiming an expired lease.
    fn claim_init_lease(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<InitLeaseAttempt, Self::Err>> + Send;

    /// Extend initialization while the caller still owns an unexpired lease.
    fn renew_init_lease(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<InitRenewalAttempt, Self::Err>> + Send;

    /// Release initialization still owned by the caller; whether it was released.
    fn release_init_lease(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Atomically write the initialization outbox row and move the leased job
    /// to `InProgress`; false, writing nothing, when the lease is not held.
    fn finalize_initialization(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Fail an active job; whether it was active.
    fn fail_backfill_job(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Atomically complete the job and write its completion outbox row. An
    /// `Init` job needs its unexpired lease; an `InProgress` one takes none.
    fn complete_backfill_job(
        &self,
        job_id: Uuid,
        init_lease_token: Option<Uuid>,
    ) -> impl Future<Output = Result<CompletionAttempt, Self::Err>> + Send;

    /// Whether completion effects still need to run.
    fn completion_effects_pending(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Claim pending completion effects, reclaiming an expired lease.
    fn claim_completion_effects(
        &self,
        job_id: Uuid,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Extend a completion-effects lease the caller owns; whether it was extended.
    fn renew_completion_effects(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Release a completion-effects lease the caller owns; whether it was released.
    fn release_completion_effects(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Retire completion effects under an unexpired lease; fails otherwise.
    fn mark_completion_effects_complete(
        &self,
        job_id: Uuid,
        lease_token: Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Cancel the inbox's active jobs; how many were cancelled.
    fn cancel_active_jobs_by_link_id(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<usize, Self::Err>> + Send;

    /// Set the job's thread budget; fails when the job does not exist.
    fn update_job_total_threads(
        &self,
        job_id: Uuid,
        num_threads: i32,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Add to the job's retrieved-thread count; fails when the job does not exist.
    fn update_job_threads_retrieved_count(
        &self,
        job_id: Uuid,
        num_threads: i32,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
