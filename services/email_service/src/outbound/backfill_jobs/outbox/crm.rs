use super::*;
async fn drain(db: &PgPool, sqs: &sqs_client::SQS) -> anyhow::Result<()> {
    email_core::backfill_jobs::outbox::drain_crm(
        &PgBackfillOutbox(db.clone()),
        &BackfillOutboxSqs(sqs.clone()),
    )
    .await
}
mod test;
