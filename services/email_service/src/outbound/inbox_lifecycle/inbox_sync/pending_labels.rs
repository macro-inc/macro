use crate::outbound::backfill_jobs::{PgBackfillJobs, worker::PgBackfillWorker};
use futures::future::BoxFuture;
use sqlx::PgPool;
use uuid::Uuid;
use {
    email_core::mailbox::inbox_sync::read_pending_around,
    email_core::mailbox::inbox_sync::resync_snapshot,
};
mod test;

async fn read_around<T: Send>(
    db: &PgPool,
    message: Uuid,
    read: BoxFuture<'_, T>,
) -> Result<
    email_core::mailbox::inbox_sync::PendingAroundRead<T>,
    email_core::backfill_jobs::worker::BackfillDatabaseError,
> {
    read_pending_around(
        &PgBackfillWorker {
            jobs: PgBackfillJobs(db.clone()),
        },
        message,
        read,
    )
    .await
}
async fn resync_around<T: Send>(
    db: &PgPool,
    message: Uuid,
    read: BoxFuture<'_, T>,
) -> Result<
    (T, email_core::mailbox::inbox_sync::InboxSyncResync),
    email_core::backfill_jobs::worker::BackfillDatabaseError,
> {
    resync_snapshot(
        &PgBackfillWorker {
            jobs: PgBackfillJobs(db.clone()),
        },
        message,
        read,
    )
    .await
}
