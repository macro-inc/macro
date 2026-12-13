//! Durable publication of email backfill outbox rows.
use sqlx::PgPool;
use sqs_client::SQS;
use tracing::Instrument as _;
use {
    email_core::backfill_jobs::outbox::drain_crm,
    email_core::backfill_jobs::outbox::drain_email_completion,
    email_core::backfill_jobs::outbox::drain_email_init,
};

/// Continuously publish email backfill and CRM consent requests.
pub fn run(
    db: PgPool,
    sqs: SQS,
    cancellation_token: tokio_util::sync::CancellationToken,
) -> impl Future<Output = ()> {
    run_outbox(db, sqs, cancellation_token)
}
// No span covers the loop: it runs as long as the process, and a span
// around it made every round's spans one trace that never ended. Each round
// is a trace of its own.
async fn run_outbox(db: PgPool, sqs: SQS, cancellation_token: tokio_util::sync::CancellationToken) {
    let db = crate::outbound::backfill_jobs::outbox::PgBackfillOutbox(db);
    let sqs = crate::outbound::backfill_jobs::outbox::BackfillOutboxSqs(sqs);
    loop {
        if cancellation_token.is_cancelled() {
            return;
        }
        drain_round(&db, &sqs)
            .instrument(tracing::info_span!(parent: None, "email.backfill_outbox.round"))
            .await;
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {}
            _ = cancellation_token.cancelled() => return,
        }
    }
}

async fn drain_round(
    db: &crate::outbound::backfill_jobs::outbox::PgBackfillOutbox,
    sqs: &crate::outbound::backfill_jobs::outbox::BackfillOutboxSqs,
) {
    drain_crm(db, sqs)
        .await
        .inspect_err(|error| {
            tracing::error!(error = ?error, "failed to publish CRM consent backfill");
        })
        .ok();
    drain_email_init(db, sqs)
        .await
        .inspect_err(|error| {
            tracing::error!(error = ?error, "failed to publish email backfill init outbox");
        })
        .ok();
    drain_email_completion(db, sqs)
        .await
        .inspect_err(|error| {
            tracing::error!(error = ?error, "failed to publish email completion outbox");
        })
        .ok();
}
