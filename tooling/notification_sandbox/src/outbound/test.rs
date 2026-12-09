use std::{
    io,
    sync::{Arc, Mutex},
};

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::{
    models::{
        apple::APNSPushNotification,
        mobile::{MessageAttributes, PushType},
        rate_limit::{RateLimitConfig, RateLimitKey},
    },
    ports::{NotificationSender, RealtimeSender},
};
use rate_limit_core::RateLimitPort;
use redis::ConnectionAddr;
use sqlx::postgres::PgSslMode;
use tokio::sync::mpsc;
use tracing_subscriber::EnvFilter;

use super::{
    config::SandboxEnvConfig,
    connect::{build_postgres_options, build_redis_connection_info},
    interactive_mobile::InteractiveMobileSender,
    logging_realtime::LoggingRealtimeSender,
    noop_rate_limiter::NoOpRateLimitPort,
    telemetry::subscriber,
};
use crate::core::target::{SigningSecret, parse_local_postgres_url, parse_local_redis_url};

#[test]
fn builds_explicit_postgres_and_redis_connection_options() {
    let pg_target = parse_local_postgres_url(
        "postgres://localuser:secret123@127.0.0.1:5433/macrodb?sslmode=disable",
    )
    .expect("valid pg url");
    let pg_opts = build_postgres_options(&pg_target);
    assert_eq!(pg_opts.get_host(), "127.0.0.1");
    assert_eq!(pg_opts.get_port(), 5433);
    assert_eq!(pg_opts.get_database(), Some("macrodb"));
    assert_eq!(pg_opts.get_username(), "localuser");
    assert!(matches!(pg_opts.get_ssl_mode(), PgSslMode::Disable));
    assert_eq!(pg_opts.get_application_name(), Some("notification_sandbox"));

    let redis_target =
        parse_local_redis_url("rediss://default:secret456@[::1]:6380/2").expect("valid redis url");
    let redis_info = build_redis_connection_info(&redis_target).expect("redis conn info");
    assert!(matches!(
        redis_info.addr(),
        ConnectionAddr::TcpTls { host, port, insecure: false, .. } if host == "::1" && *port == 6380
    ));
    assert_eq!(redis_info.redis_settings().db(), 2);
    assert_eq!(redis_info.redis_settings().username(), Some("default"));
    assert_eq!(redis_info.redis_settings().password(), Some("secret456"));
}

#[test]
fn env_config_debug_redacts_all_secrets() {
    let cfg = SandboxEnvConfig::from_parts(
        Some("postgres://user:pg-secret@localhost:5432/macrodb".to_owned()),
        Some("redis://:redis-secret@localhost:6379/0".to_owned()),
        SigningSecret::from_optional_env(Some("hmac-secret-value")),
    );
    let rendered = format!("{cfg:?}");
    assert!(!rendered.contains("pg-secret"));
    assert!(!rendered.contains("redis-secret"));
    assert!(!rendered.contains("hmac-secret-value"));
    assert!(rendered.contains("REDACTED"));
}

#[tokio::test]
async fn sandbox_adapters_work_offline_without_panics() {
    // LoggingRealtimeSender buffers output onto egress channel instead of stdout.
    let (log_tx, mut log_rx) = mpsc::unbounded_channel();
    let realtime = LoggingRealtimeSender::new(log_tx);
    let user = MacroUserIdStr::try_from_email("alice@example.com").expect("valid");
    let delivered = realtime
        .send_notifications(std::slice::from_ref(&user), &"payload")
        .await
        .expect("realtime send");
    assert!(delivered.contains(&user));
    let log_line = log_rx.recv().await.expect("buffered realtime log");
    assert!(log_line.contains("delivered to 1 recipient(s)"));

    // NoOpRateLimitPort always allows.
    let rate_limit = NoOpRateLimitPort;
    let check = rate_limit
        .check(
            RateLimitKey::from_str_hashed(&"sandbox"),
            RateLimitConfig::new(10, std::time::Duration::from_secs(60)),
        )
        .await
        .expect("rate limit check");
    assert!(matches!(check, Ok(0)));

    // InteractiveMobileSender delegates push confirmation through channel.
    let (prompt_tx, mut prompt_rx) = mpsc::unbounded_channel();
    let mobile = InteractiveMobileSender { prompt_tx };
    let send_task = tokio::spawn(async move {
        mobile
            .send_ios_push_notification(
                "arn:aws:sns:sandbox:000:endpoint/APNS/sandbox/endpoint-1",
                &APNSPushNotification {
                    aps: Default::default(),
                    push_notification_data: "test",
                },
                &MessageAttributes {
                    push_type: PushType::Alert,
                    collapse_key: "sandbox".to_owned(),
                },
            )
            .await
    });
    let prompt = prompt_rx.recv().await.expect("received prompt request");
    assert!(prompt.endpoint_arn.ends_with("/endpoint-1"));
    let expected_id = prompt.message_id.clone();
    prompt.reply.send(true).expect("send reply");
    let returned_id = send_task.await.expect("task join").expect("push succeeded");
    assert_eq!(returned_id, expected_id);
}

#[derive(Clone, Default)]
struct BufferWriter(Arc<Mutex<Vec<u8>>>);

struct BufferGuard(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufferWriter {
    type Writer = BufferGuard;

    fn make_writer(&'a self) -> Self::Writer {
        BufferGuard(Arc::clone(&self.0))
    }
}

#[test]
fn tracing_subscriber_filters_out_non_sandbox_targets_even_at_trace_level() {
    let buffer = BufferWriter::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(target: "notification_sandbox::connect", "sandbox-visible-event");
        tracing::trace!(target: "sqlx::query", "sensitive-sql-secret");
        tracing::trace!(target: "aws_sdk_sns::client", "sensitive-aws-secret");
    });

    let captured = String::from_utf8(
        buffer
            .0
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone(),
    )
    .expect("utf8");
    assert!(captured.contains("sandbox-visible-event"));
    assert!(!captured.contains("sensitive-sql-secret"));
    assert!(!captured.contains("sensitive-aws-secret"));
}
