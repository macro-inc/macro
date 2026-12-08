use crate::composition::workers::{CrmServiceType, NotificationIngressType, PubSubEventBroker};
use crate::outbound::email_api::GmailApi;
use crate::pubsub::link_manager::context::LinkManagerContext;
use crate::pubsub::link_manager::process;
use crate::pubsub::worker_lifecycle::run_until_cancelled;
use crate::util::redis::RedisClient;
use authentication_service_client::AuthServiceClient;
use connection_gateway_client::client::ConnectionGatewayClient;
use email_types::email::service::pubsub::{LinkManagerLane, LinkManagerMessage};
use futures::StreamExt;
use sqlx::PgPool;
use sqs_client::SQS;
use std::convert::Infallible;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::time::{Instant, MissedTickBehavior, interval_at};
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

#[cfg(test)]
mod test;

/// Production composition; concrete adapters stay at the worker boundary.
pub(crate) type LinkManager = email_core::mailbox::link_manager::LinkManagerService<
    crate::outbound::message_labels::gmail_ops::PgGmailOps,
    Arc<crate::composition::InboxHealth>,
    Arc<crate::composition::InboxLifecycle>,
    crate::outbound::link_manager::ReauthNotifier,
    PubSubEventBroker,
    email_core::mailbox::link_manager::deletion::LinkDeletionService<
        crate::outbound::link_manager::PgLinkDeletion,
        crate::outbound::link_manager::DeletionGmail,
        crate::outbound::link_manager::DeletionAuth,
        CrmServiceType,
        email_core::mailbox::link_manager::purge::LinkPurgeService<
            email_outbound::mailbox_pg::PgMailboxSync,
        >,
        crate::outbound::link_manager::DeletionRefresh,
        PubSubEventBroker,
    >,
>;

/// How long each renewal hides a message being processed from other workers.
const VISIBILITY_EXTENSION_SECONDS: i32 = 300;
/// How often a message being processed renews its visibility. Several renewals fit in one
/// extension, so a failed renewal doesn't expose the message.
const VISIBILITY_RENEWAL_INTERVAL: Duration = Duration::from_secs(60);

/// Builds the production context after the existing cancellable provider initialization.
#[expect(
    clippy::too_many_arguments,
    reason = "preserves the worker composition inputs"
)]
pub(crate) async fn context(
    worker: sqs_worker::SQSWorker,
    db: PgPool,
    email_api: GmailApi,
    imap_gateway: crate::outbound::email_api::imap::ImapMailboxGateway,
    auth_service_client: AuthServiceClient,
    redis_client: RedisClient,
    sqs_client: SQS,
    crm_service: CrmServiceType,
    connection_gateway_client: ConnectionGatewayClient,
    notification_ingress_service: Arc<NotificationIngressType>,
    macro_event_broker: PubSubEventBroker,
    contacts_ingress: Arc<crate::composition::ContactsProducer>,
    cancellation_token: CancellationToken,
) -> Option<LinkManagerContext> {
    let outlook = loop {
        let result = async {
            let connection = redis_client
                .inner
                .get_multiplexed_async_connection()
                .await?;
            Ok::<_, anyhow::Error>(
                email_api_client_outbound::OutlookApiClientRepository::with_gate(Arc::new(
                    crate::outbound::email_api::RedisMicrosoftRequestGate::new(
                        connection,
                        email_api_client_outbound::microsoft_gate::RequestBudget::Live,
                    ),
                ))?,
            )
        }
        .await;
        match result {
            Ok(provider) => break provider,
            Err(error) => tracing::warn!(
                ?error,
                "Inbox lifecycle client initialization failed; retrying"
            ),
        }
        #[expect(
            clippy::question_mark,
            reason = "preserves the original cancellation branch for the code-motion audit"
        )]
        if run_until_cancelled(
            &cancellation_token,
            tokio::time::sleep(std::time::Duration::from_secs(2)),
        )
        .await
        .is_none()
        {
            return None;
        }
    };
    let inbox_lifecycle = Arc::new(crate::composition::inbox_lifecycle(
        imap_gateway.engine.clone(),
        outlook,
        db.clone(),
        auth_service_client.clone(),
        sqs_client.clone(),
        connection_gateway_client.clone(),
    ));
    let inbox_health = Arc::new(crate::composition::inbox_health(
        crate::outbound::inbox_health::PgInboxHealth {
            db: db.clone(),
            redis: redis_client.clone(),
            queue: sqs_client.clone(),
        },
        imap_gateway.clone(),
        email_api.clone(),
        auth_service_client.clone(),
        macro_event_broker.clone(),
        contacts_ingress.clone(),
    ));
    let ctx = LinkManagerContext {
        sqs_worker: worker.clone(),
        service: Arc::new(email_core::mailbox::link_manager::LinkManagerService {
            repository: crate::outbound::message_labels::gmail_ops::PgGmailOps(db.clone()),
            health: inbox_health,
            lifecycle: inbox_lifecycle,
            notifications: crate::outbound::link_manager::ReauthNotifier(
                notification_ingress_service,
            ),
            broker: macro_event_broker.clone(),
            deletion: email_core::mailbox::link_manager::deletion::LinkDeletionService {
                purge: email_core::mailbox::link_manager::purge::LinkPurgeService {
                    repository: email_outbound::mailbox_pg::PgMailboxSync::new(
                        db.clone(),
                        email_core::models::UserProvider::Outlook,
                    ),
                },
                repository: crate::outbound::link_manager::PgLinkDeletion(db),
                gmail: crate::outbound::link_manager::DeletionGmail {
                    api: email_api,
                    cache: redis_client,
                },
                auth: crate::outbound::link_manager::DeletionAuth(auth_service_client),
                crm: crm_service,
                refresh: crate::outbound::link_manager::DeletionRefresh {
                    gateway: connection_gateway_client,
                    contacts: contacts_ingress,
                },
                broker: macro_event_broker,
            },
        }),
    };
    Some(ctx)
}

/// Ingests one lane's SQS messages until cancellation is requested.
///
/// A batch already returned by SQS is fully processed before shutdown.
#[expect(
    clippy::too_many_arguments,
    reason = "preserves the worker composition inputs"
)]
pub async fn run_worker_with_cancellation(
    lane: LinkManagerLane,
    worker: sqs_worker::SQSWorker,
    db: PgPool,
    email_api: GmailApi,
    imap_gateway: crate::outbound::email_api::imap::ImapMailboxGateway,
    auth_service_client: AuthServiceClient,
    redis_client: RedisClient,
    sqs_client: SQS,
    crm_service: CrmServiceType,
    connection_gateway_client: ConnectionGatewayClient,
    notification_ingress_service: Arc<NotificationIngressType>,
    macro_event_broker: PubSubEventBroker,
    contacts_ingress: Arc<crate::composition::ContactsProducer>,
    cancellation_token: CancellationToken,
) {
    let Some(ctx) = context(
        worker.clone(),
        db,
        email_api,
        imap_gateway,
        auth_service_client,
        redis_client,
        sqs_client,
        crm_service,
        connection_gateway_client,
        notification_ingress_service,
        macro_event_broker,
        contacts_ingress,
        cancellation_token.clone(),
    )
    .await
    else {
        return;
    };
    loop {
        let worker_result = tokio::spawn({
            let ctx = ctx.clone();
            let worker = worker.clone();
            let cancellation_token = cancellation_token.clone();
            async move {
                loop {
                    let Some(receive_result) = run_until_cancelled(
                        &cancellation_token,
                        worker.receive_messages(),
                    )
                    .await
                    else {
                        return;
                    };

                    match receive_result {
                        Ok(messages) => {
                            if messages.is_empty() {
                                continue;
                            }
                            let result = futures::stream::iter(messages.iter())
                                .then(|message| {
                                    let ctx = ctx.clone();
                                    let worker = &worker;
                                    let (span, decoded) =
                                        delivery_span(lane, message, SystemTime::now());
                                    async move {
                                        let result = while_renewing_visibility(
                                            || {
                                                worker.extend_visibility(
                                                    message,
                                                    VISIBILITY_EXTENSION_SECONDS,
                                                )
                                            },
                                            process::process_message(ctx, message, decoded),
                                        )
                                        .instrument(span)
                                        .await;

                                        match result {
                                            Ok(_) => Ok(()),
                                            Err(e) => Err((
                                                message
                                                    .message_id
                                                    .clone()
                                                    .unwrap_or("".to_string()),
                                                e,
                                            )),
                                        }
                                    }
                                })
                                .collect::<Vec<Result<(), (String, anyhow::Error)>>>()
                                .await;

                            let errors = result
                                .into_iter()
                                .filter_map(|result| result.err())
                                .collect::<Vec<(String, anyhow::Error)>>();

                            if !errors.is_empty() {
                                for (message_id, error) in errors {
                                    tracing::error!(message_id, error=?error, "error processing message");
                                }
                            }
                        }
                        Err(e) => {
                            tracing::error!(error=?e, "error receiving messages");
                        }
                    }
                }
            }
        })
        .await;

        if cancellation_token.is_cancelled() {
            return;
        }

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
        if run_until_cancelled(
            &cancellation_token,
            tokio::time::sleep(std::time::Duration::from_secs(5)),
        )
        .await
        .is_none()
        {
            return;
        }
    }
}

/// Opens the consume span of one delivery on `lane` and decodes it inside it.
///
/// The span records the lane, the message's kind (its `operation`) and how long
/// it waited in the queue, counted from when SQS first accepted it, so a removal's
/// wait behind other work reads straight off its span.
fn delivery_span(
    lane: LinkManagerLane,
    message: &aws_sdk_sqs::types::Message,
    now: SystemTime,
) -> (tracing::Span, anyhow::Result<LinkManagerMessage>) {
    let span = tracing::info_span!(
        "email.link_manager.message",
        message_id = message.message_id.as_deref(),
        lane = %lane,
        kind = tracing::field::Empty,
        queue_wait_ms = tracing::field::Empty,
    );
    // Numeric, so the wait aggregates as a measure.
    if let Some(wait) = sqs_worker::queue_wait(message, now) {
        span.record(
            "queue_wait_ms",
            i64::try_from(wait.as_millis()).unwrap_or(i64::MAX),
        );
    }
    let decoded = span.in_scope(|| process::extract_message(message));
    if let Ok(decoded) = &decoded {
        span.record("kind", <&'static str>::from(decoded));
    }
    (span, decoded)
}

/// Runs `work` while calling `renew` every [`VISIBILITY_RENEWAL_INTERVAL`], so a message
/// that outlives the queue's visibility timeout (a large mailbox purge) isn't redelivered
/// and processed a second time while the first run is still going.
async fn while_renewing_visibility<T, R, RenewFuture>(renew: R, work: impl Future<Output = T>) -> T
where
    R: FnMut() -> RenewFuture,
    RenewFuture: Future<Output = anyhow::Result<()>>,
{
    tokio::select! {
        output = work => output,
        never = renew_visibility(renew) => match never {},
    }
}

async fn renew_visibility<R, RenewFuture>(mut renew: R) -> Infallible
where
    R: FnMut() -> RenewFuture,
    RenewFuture: Future<Output = anyhow::Result<()>>,
{
    let mut ticks = interval_at(
        Instant::now() + VISIBILITY_RENEWAL_INTERVAL,
        VISIBILITY_RENEWAL_INTERVAL,
    );
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        // A failed renewal is retried on the next tick; the work keeps running either way.
        renew().await.ok();
    }
}
