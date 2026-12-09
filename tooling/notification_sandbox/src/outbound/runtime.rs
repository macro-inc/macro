//! Concrete sandbox runtime composing local Postgres, local Redis, and AWS adapters.

use std::{sync::Arc, time::Duration};

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::{
    models::email_notification_digest::{
        EmailBlockList, NotificationSetBuilder, StateMachineDecisionC, StateMachineDriverA,
        StateMachineDriverB, StateMachineDriverC,
        ports::{
            ClaimResult, LastOnlineChecker, MessageId, PushNotificationChecker,
            UserExistenceChecker,
        },
    },
    ports::NotificationEgress,
    service::{NotificationEgressService, NotificationIngress, NotificationIngressService},
};
use notification_outbound::{
    digest_batcher::RedisDigestBatcher, email::EmailAdapter,
    message_receipt_repository::DbMessageReceiptRepository, mobile::MobilePushAdapter,
    repository::DbNotificationRepository,
};
use rate_limit_core::RateLimitServiceImpl;
use rootcause::Report;
use sqlx::PgPool;
use tokio::sync::mpsc;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{
    core::{
        config::{DEFAULT_APNS_BUNDLE_ID, SandboxConfig, SandboxSnsConfig, build_device_endpoints},
        notification::{
            NeverMatchNotification, SandboxNotification, build_digest_notification,
            build_sandbox_notification_request,
        },
        ports::{PushPromptRequest, SandboxBackend, SendNotificationOutcome},
        target::SigningSecret,
    },
    outbound::{
        connect::{connect_postgres, connect_redis},
        interactive_mobile::{InteractiveMobileSender, SandboxMobileSender},
        logging_realtime::LoggingRealtimeSender,
        mpsc_queue::MpscQueue,
        noop_rate_limiter::NoOpRateLimitPort,
        sandbox_repository::SandboxNotificationRepository,
    },
};

const EGRESS_POLL_INTERVAL: Duration = Duration::from_millis(500);

type SandboxEgressService = NotificationEgressService<
    MpscQueue,
    DbNotificationRepository<PgPool>,
    LoggingRealtimeSender,
    SandboxMobileSender,
    EmailAdapter<aws_sdk_sesv2::Client>,
    RateLimitServiceImpl<NoOpRateLimitPort>,
    StateMachineDriverB<RedisDigestBatcher, DbMessageReceiptRepository>,
    RedisDigestBatcher,
>;

/// Wired local sandbox runtime implementing [`SandboxBackend`].
pub(crate) struct LiveSandboxRuntime<U, P, O>
where
    U: UserExistenceChecker,
    P: PushNotificationChecker,
    O: LastOnlineChecker,
{
    ingress_service: NotificationIngressService<
        SandboxNotificationRepository,
        MpscQueue,
        StateMachineDriverA<U, P, O, RedisDigestBatcher>,
    >,
    egress_service: Arc<SandboxEgressService>,
    state_machine_c: StateMachineDriverC<
        RedisDigestBatcher,
        DbMessageReceiptRepository,
        DbNotificationRepository<PgPool>,
    >,
}

/// Interactive channels created when connecting [`LiveSandboxRuntime`].
pub(crate) struct RuntimeHandles {
    pub(crate) prompt_rx: mpsc::UnboundedReceiver<PushPromptRequest>,
    pub(crate) egress_log_rx: mpsc::UnboundedReceiver<String>,
}

impl<U, P, O> LiveSandboxRuntime<U, P, O>
where
    U: UserExistenceChecker + Send + Sync + 'static,
    P: PushNotificationChecker + Send + Sync + 'static,
    O: LastOnlineChecker + Send + Sync + 'static,
{
    /// Connect to local Postgres and Redis, load AWS config once, and spawn the egress worker.
    pub(crate) async fn connect(
        config: &SandboxConfig,
        user_checker: U,
        notification_checker: P,
        online_checker: O,
        shutdown: CancellationToken,
        tasks: &TaskTracker,
    ) -> Result<(Self, RuntimeHandles), Report> {
        let db = connect_postgres(&config.database).await?;
        let redis_conn = connect_redis(&config.redis).await?;

        let queue = MpscQueue::new();
        let device_endpoints =
            build_device_endpoints(&config.recipient, &config.sns, config.num_endpoints);
        let sandbox_repo = SandboxNotificationRepository::new(
            DbNotificationRepository::new(db.clone()),
            device_endpoints,
        );

        let block_list = if config.is_blocked {
            EmailBlockList::new::<SandboxNotification>()
        } else {
            EmailBlockList::new::<NeverMatchNotification>()
        };

        let state_machine_a = StateMachineDriverA {
            user_checker,
            notification_checker,
            online_checker,
            digest_batcher: RedisDigestBatcher::new(redis_conn.clone()),
            block_list,
            digest_window: config.digest_window,
            online_duration_threshold: config.online_threshold,
        };

        let ingress_service =
            NotificationIngressService::new(sandbox_repo, queue.clone(), state_machine_a);

        // Load AWS configuration once for SES and optional real SNS publishing.
        let aws_config = macro_aws_config::get_macro_aws_config().await;
        let (prompt_tx, prompt_rx) = mpsc::unbounded_channel();
        let (egress_log_tx, egress_log_rx) = mpsc::unbounded_channel();

        let mobile_sender = match &config.sns {
            SandboxSnsConfig::Mock => {
                SandboxMobileSender::Interactive(InteractiveMobileSender { prompt_tx })
            }
            SandboxSnsConfig::Real { .. } => SandboxMobileSender::Real(MobilePushAdapter {
                push_service: aws_sdk_sns::Client::new(&aws_config),
                apns_bundle_id: DEFAULT_APNS_BUNDLE_ID.to_owned(),
                voip_bundle_id: None,
            }),
        };

        let email_adapter = EmailAdapter::new(
            aws_sdk_sesv2::Client::new(&aws_config),
            config.from_email.as_str().to_owned(),
            None,
        );

        let egress_service = Arc::new(NotificationEgressService {
            queue,
            repository: DbNotificationRepository::new(db.clone()),
            realtime: LoggingRealtimeSender::new(egress_log_tx.clone()),
            mobile: mobile_sender,
            email: email_adapter,
            rate_limiter: RateLimitServiceImpl {
                repo: NoOpRateLimitPort,
            },
            state_machine: StateMachineDriverB {
                message_receipt_repo: DbMessageReceiptRepository::new(db.clone()),
                digest_batcher: RedisDigestBatcher::new(redis_conn.clone()),
                digest_window: config.digest_window,
            },
            digest_batcher: RedisDigestBatcher::new(redis_conn.clone()),
        });

        let egress_bg = Arc::clone(&egress_service);
        tasks.spawn(async move {
            loop {
                let results = tokio::select! {
                    () = shutdown.cancelled() => break,
                    results = egress_bg.poll_and_deliver() => results,
                };
                for result in &results {
                    let line = match result {
                        Ok(success) => format!("  [egress] SUCCESS ({success:?})"),
                        Err(err) => format!("  [egress] FAILED ({err})"),
                    };
                    let _ = egress_log_tx.send(line);
                }

                tokio::select! {
                    () = shutdown.cancelled() => break,
                    () = tokio::time::sleep(EGRESS_POLL_INTERVAL) => {}
                }
            }
        });

        let state_machine_c = StateMachineDriverC {
            message_receipt_repo: DbMessageReceiptRepository::new(db.clone()),
            digest_batcher: RedisDigestBatcher::new(redis_conn),
            notif_repo: DbNotificationRepository::new(db),
            digest_window: config.digest_window,
        };

        Ok((
            Self {
                ingress_service,
                egress_service,
                state_machine_c,
            },
            RuntimeHandles {
                prompt_rx,
                egress_log_rx,
            },
        ))
    }
}

impl<U, P, O> SandboxBackend for LiveSandboxRuntime<U, P, O>
where
    U: UserExistenceChecker + Send + Sync + 'static,
    P: PushNotificationChecker + Send + Sync + 'static,
    O: LastOnlineChecker + Send + Sync + 'static,
{
    async fn send_sandbox_notification(
        &self,
        recipient: &MacroUserIdStr<'static>,
    ) -> Result<SendNotificationOutcome, Report> {
        let request = build_sandbox_notification_request(recipient)?;
        match self.ingress_service.send_notification(request).await? {
            Some(result) => Ok(SendNotificationOutcome::Created {
                notification_id: result.notification_id,
                recipient_count: result.notified_recipients.len(),
            }),
            None => Ok(SendNotificationOutcome::FilteredOut),
        }
    }

    async fn mark_message_as_failed(
        &self,
        message_id: MessageId,
    ) -> Result<StateMachineDecisionC, Report> {
        self.state_machine_c
            .mark_message_as_failed(message_id)
            .await
    }

    async fn poll_email_digests(
        &self,
        signing_secret: &SigningSecret,
    ) -> Result<ClaimResult<()>, Report> {
        let secret = signing_secret.clone();
        let digest_to_sandbox = move |batch| build_digest_notification(batch, &secret);
        self.egress_service
            .poll_email_digests(&digest_to_sandbox)
            .await
    }
}
