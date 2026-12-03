use std::sync::Arc;

use tokio::sync::Semaphore;

use crate::process::convert;

/// Runs the worker in a loop to handle restarting should it fail.
///
/// The worker converts at most `slots` messages at once.
pub async fn run_worker(
    worker: sqs_worker::SQSWorker,
    s3_client: s3_client::S3,
    lambda_client: lambda_client::Lambda,
    slots: usize,
) {
    // Created once, so conversions a crashed loop started keep their slots
    // until they finish.
    let slots = Arc::new(Semaphore::new(slots));
    loop {
        let worker_result = tokio::spawn({
            let worker = worker.clone();
            let s3_client = s3_client.clone();
            let lambda_client = lambda_client.clone();
            let slots = slots.clone();
            async move {
                tracing::info!("worker started");
                loop {
                    let receive = |wanted| {
                        worker.receive_messages_up_to(wanted, worker.wait_time_seconds())
                    };
                    let process = |message: aws_sdk_sqs::types::Message| {
                        let worker = worker.clone();
                        let s3_client = s3_client.clone();
                        let lambda_client = lambda_client.clone();
                        async move {
                            let result = convert::process_message(
                                &worker,
                                &s3_client,
                                &lambda_client,
                                &message,
                            )
                            .await;

                            if let Err(e) = &result {
                                tracing::error!(message_id=?message.message_id, error=?e, "error processing message");
                            }
                        }
                    };
                    fill_slots(&slots, receive, process).await;
                }
            }
        })
        .await;

        match worker_result {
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
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

/// Waits for a free slot, receives at most as many messages as there are free
/// slots, and starts each message in a slot of its own.
///
/// A slot frees as soon as its message is done, so a slow conversion holds
/// only its own slot: the next receive waits for any slot, not for the
/// slowest message received with it.
pub(crate) async fn fill_slots<M, Received, Work>(
    slots: &Arc<Semaphore>,
    receive: impl FnOnce(i32) -> Received,
    process: impl Fn(M) -> Work,
) where
    Received: Future<Output = anyhow::Result<Vec<M>>>,
    Work: Future<Output = ()> + Send + 'static,
{
    let Ok(mut free) = slots.clone().acquire_owned().await else {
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
            return;
        }
    };

    for message in messages {
        let slot = free.split(1);
        let work = process(message);
        tokio::spawn(async move {
            work.await;
            drop(slot);
        });
    }
}
