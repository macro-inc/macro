use std::{sync::Arc, time::Duration};

use tokio::sync::Semaphore;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::process::convert;

/// How long the worker waits after a failed receive before it tries again.
pub(crate) const RECEIVE_RETRY_DELAY: Duration = Duration::from_secs(1);

/// Runs the worker in a loop to handle restarting should it fail.
///
/// The worker converts at most `slots` messages at once, each in a task on
/// `conversions`. Once `shutdown` is cancelled it receives no more messages
/// and returns; the conversions it started run on to the end.
pub async fn run_worker(
    worker: sqs_worker::SQSWorker,
    s3_client: s3_client::S3,
    lambda_client: lambda_client::Lambda,
    db: sqlx::PgPool,
    slots: usize,
    shutdown: CancellationToken,
    conversions: TaskTracker,
) {
    // Created once, so conversions a crashed loop started keep their slots
    // until they finish.
    let slots = Arc::new(Semaphore::new(slots));
    loop {
        let worker_result = tokio::spawn({
            let worker = worker.clone();
            let s3_client = s3_client.clone();
            let lambda_client = lambda_client.clone();
            let db = db.clone();
            let slots = slots.clone();
            let shutdown = shutdown.clone();
            let conversions = conversions.clone();
            async move {
                tracing::info!("worker started");
                while !shutdown.is_cancelled() {
                    let receive = |wanted| {
                        worker.receive_messages_up_to(wanted, worker.wait_time_seconds())
                    };
                    let process = |message: aws_sdk_sqs::types::Message| {
                        let worker = worker.clone();
                        let s3_client = s3_client.clone();
                        let lambda_client = lambda_client.clone();
                        let db = db.clone();
                        async move {
                            let result = convert::process_message(
                                &worker,
                                &s3_client,
                                &lambda_client,
                                &db,
                                &message,
                            )
                            .await;

                            if let Err(e) = &result {
                                tracing::error!(message_id=?message.message_id, error=?e, "error processing message");
                            }
                        }
                    };
                    let release = |message: aws_sdk_sqs::types::Message| {
                        let worker = worker.clone();
                        async move {
                            // extend_visibility logs its own failure.
                            let _ = worker.extend_visibility(&message, 0).await;
                        }
                    };
                    fill_slots(&slots, &shutdown, &conversions, receive, process, release)
                        .await;
                }
            }
        })
        .await;

        match worker_result {
            Ok(_) if shutdown.is_cancelled() => {
                tracing::info!("worker stopped receiving for shutdown");
                return;
            }
            Ok(_) => {
                // This should never be hit
                tracing::error!("worker exited successfully?");
            }
            Err(e) => {
                tracing::error!(error=?e, "worker crashed with error");
            }
        }

        // Add a delay before restarting to avoid rapid restart loops
        tracing::info!("WORKER RESTARTING...");
        tokio::select! {
            () = shutdown.cancelled() => return,
            () = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
}

/// Waits for a free slot, receives at most as many messages as there are free
/// slots, and starts each message in a slot of its own, as a task on
/// `conversions`.
///
/// A slot frees as soon as its message is done, so a slow conversion holds
/// only its own slot: the next receive waits for any slot, not for the
/// slowest message received with it. Once `shutdown` is cancelled it stops
/// waiting and receives nothing. A receive already sent runs to the end, since
/// dropping it could hide messages SQS has handed out until their visibility
/// timeout; its messages are given to `release` instead of started, so
/// another task takes them at once rather than this one running them past
/// its stop.
pub(crate) async fn fill_slots<M, Received, Work, Released>(
    slots: &Arc<Semaphore>,
    shutdown: &CancellationToken,
    conversions: &TaskTracker,
    receive: impl FnOnce(i32) -> Received,
    process: impl Fn(M) -> Work,
    release: impl Fn(M) -> Released,
) where
    Received: Future<Output = anyhow::Result<Vec<M>>>,
    Work: Future<Output = ()> + Send + 'static,
    Released: Future<Output = ()>,
{
    let free = tokio::select! {
        biased;
        () = shutdown.cancelled() => return,
        free = slots.clone().acquire_owned() => free,
    };
    let Ok(mut free) = free else {
        return;
    };
    let more = u32::try_from(slots.available_permits()).unwrap_or(0);
    if let Ok(more) = slots.clone().try_acquire_many_owned(more) {
        free.merge(more);
    }
    let wanted = i32::try_from(free.num_permits()).unwrap_or(i32::MAX);

    let messages = match receive(wanted).await {
        Ok(messages) => messages,
        Err(e) => {
            tracing::error!(error=?e, "error receiving messages");
            drop(free);
            tokio::select! {
                () = shutdown.cancelled() => {}
                () = tokio::time::sleep(RECEIVE_RETRY_DELAY) => {}
            }
            return;
        }
    };

    if shutdown.is_cancelled() {
        futures::future::join_all(messages.into_iter().map(release)).await;
        return;
    }

    for message in messages {
        let slot = free.split(1);
        let work = process(message);
        conversions.spawn(async move {
            work.await;
            drop(slot);
        });
    }
}
