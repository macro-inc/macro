//! Existing job queries, atomic writes, and backfill initialization messages.

pub(crate) mod outbox;
pub(crate) mod worker;

use email_backfill_core::BackfillJobStore;
use email_backfill_outbound::PgBackfillJobStore;
use email_links_core::ports::LinkReads;
use email_types::service::{
    backfill::{
        BackfillJob, BackfillJobStatus, BackfillOperation, BackfillPubsubMessage, InitPayload,
        JobScopedPayload,
    },
    link::Link,
};
use uuid::Uuid;
use {
    email_core::backfill_jobs::BackfillJobQueue, email_core::backfill_jobs::BackfillJobRepository,
};

use super::persistence_error::InboxPersistenceError;

pub struct PgBackfillJobs(pub sqlx::PgPool);

impl PgBackfillJobs {
    pub(crate) fn store(&self) -> PgBackfillJobStore {
        PgBackfillJobStore::new(self.0.clone())
    }
}

/// Keep a store failure's original error: a query failure stays the
/// `sqlx::Error` it was, so readers of its SQLSTATE still find it.
pub(crate) fn store_error(error: email_backfill_outbound::Error) -> anyhow::Error {
    match error {
        email_backfill_outbound::Error::Database(error) => error.into(),
        error => error.into(),
    }
}

impl BackfillJobRepository for PgBackfillJobs {
    type Err = InboxPersistenceError;

    async fn job(&self, id: Uuid) -> Result<Option<BackfillJob>, Self::Err> {
        Ok(self
            .store()
            .get_backfill_job(id)
            .await
            .map_err(store_error)?)
    }

    async fn job_in_inbox(&self, id: Uuid, link: Uuid) -> Result<Option<BackfillJob>, Self::Err> {
        Ok(self
            .store()
            .get_backfill_job_with_link_id(id, link)
            .await
            .map_err(store_error)?)
    }

    async fn jobs_for_user(&self, fusion_id: &str) -> Result<Vec<BackfillJob>, Self::Err> {
        Ok(self
            .store()
            .get_all_jobs_by_fusionauth_user_id(fusion_id)
            .await
            .map_err(store_error)?)
    }

    async fn active_job(&self, link: Uuid) -> Result<Option<BackfillJob>, Self::Err> {
        Ok(self
            .store()
            .get_active_backfill_job(link)
            .await
            .map_err(store_error)?)
    }

    async fn inbox(&self, link: Uuid) -> Result<Option<Link>, Self::Err> {
        Ok(email_links_outbound::PgEmailLinks::new(self.0.clone())
            .link_by_id(link)
            .await?)
    }

    async fn insert(
        &self,
        link: Uuid,
        fusion_id: &str,
        thread_limit: Option<i32>,
        is_recovery: bool,
    ) -> Result<Option<BackfillJob>, Self::Err> {
        Ok(self
            .store()
            .create_backfill_job(link, fusion_id, thread_limit, is_recovery)
            .await
            .map_err(store_error)?)
    }

    async fn set_status(&self, id: Uuid, status: BackfillJobStatus) -> Result<(), Self::Err> {
        Ok(self
            .store()
            .update_backfill_job_status(id, status)
            .await
            .map_err(store_error)?)
    }

    async fn fail_active(&self, id: Uuid) -> Result<bool, Self::Err> {
        Ok(self
            .store()
            .fail_backfill_job(id)
            .await
            .map_err(store_error)?)
    }
}

pub struct BackfillInitializationQueue(pub sqs_client::SQS);

impl BackfillJobQueue for BackfillInitializationQueue {
    type Err = InboxPersistenceError;

    async fn enqueue_initialization(&self, link: Uuid, job: Uuid) -> Result<(), Self::Err> {
        Ok(self
            .0
            .enqueue_email_backfill_message(BackfillPubsubMessage {
                backfill_operation: BackfillOperation::Init(JobScopedPayload {
                    link_id: link,
                    job_id: job,
                    payload: InitPayload {},
                }),
            })
            .await?)
    }
}
