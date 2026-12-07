use super::*;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::{IntoResponse as _, Response};
use calendar_events_core::ports::CalendarRepository as _;
use calendar_events_outbound::pg::PgCalendarRepository;
use chrono::DateTime;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use messages_core::ports::MessageError;
use opentelemetry::trace::{SpanId, TracerProvider as _};
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider, SpanData};
use rootcause::Report;
use serde_json::{Value, json};
use std::collections::HashSet;
use tracing_subscriber::{Layer as _, filter::LevelFilter, layer::SubscriberExt as _};
use {
    calendar_events_core::models::CalendarGrantIntent,
    calendar_events_core::models::GOOGLE_CALENDAR_SCOPES,
    calendar_events_core::models::GoogleScopeSet,
};

/// Ends the scheduler loop once its round has scheduled and reaped.
struct Syncs(tokio_util::sync::CancellationToken);

impl GoogleCalendarSyncRepository for Syncs {
    async fn schedule_due_google_syncs(&self, _due_before: DateTime<Utc>) -> Result<usize, Report> {
        Ok(3)
    }

    async fn reap_wedged_google_syncs(
        &self,
        _stalled_before: DateTime<Utc>,
    ) -> Result<usize, Report> {
        self.0.cancel();
        Ok(1)
    }

    async fn disable_google_accounts_without_calendar_capability(&self) -> Result<usize, Report> {
        Ok(2)
    }
}

struct Pruner;

impl CalendarChangeLogPruner for Pruner {
    async fn prune_change_log(
        &self,
        _cutoff: DateTime<Utc>,
        _batch: usize,
    ) -> Result<usize, Report> {
        Ok(7)
    }
}

struct ChannelPruner;

impl ChannelChangeLogPruner for ChannelPruner {
    async fn prune_channel_change_log(
        &self,
        _cutoff: DateTime<Utc>,
        _batch: usize,
    ) -> Result<usize, MessageError> {
        Ok(0)
    }
}

/// The drain never reaches SQS with an empty outbox.
fn unused_queue() -> CalendarBackfillQueueClient {
    let config = aws_sdk_sqs::Config::builder()
        .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
        .region(aws_sdk_sqs::config::Region::new("us-east-1"))
        .build();
    CalendarBackfillQueueClient::new(aws_sdk_sqs::Client::from_conf(config), "unused")
}

fn attribute(span: &SpanData, key: &str) -> Option<String> {
    span.attributes
        .iter()
        .find(|attribute| attribute.key.as_str() == key)
        .map(|attribute| attribute.value.to_string())
}

/// A span wrapping the whole loop never closes, so its rounds never formed a
/// finished trace; each round must be its own root span.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn each_scheduler_round_is_its_own_finished_root_span(db: PgPool) {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry().with(
        tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("calendar-outbox-test"))
            .with_filter(LevelFilter::INFO),
    );
    let _guard = tracing::subscriber::set_default(subscriber);
    let token = tokio_util::sync::CancellationToken::new();
    let scheduler = GoogleCalendarSyncScheduler::new(Syncs(token.clone()));
    let retention = CalendarChangeLogRetention::new(Pruner);
    let queue = unused_queue();

    // The first round registers the callsites. Another test thread may have
    // cached a "never" interest for them, so recompute it and measure again.
    run_round(&db, &queue, &scheduler, &retention, true, ROUND_LIMIT).await;
    tracing::callsite::rebuild_interest_cache();
    exporter.reset();

    // The loop's first round prunes, then the cancelled token ends the loop.
    let token = tokio_util::sync::CancellationToken::new();
    run(
        db.clone(),
        queue.clone(),
        GoogleCalendarSyncScheduler::new(Syncs(token.clone())),
        CalendarChangeLogRetention::new(Pruner),
        ChannelChangeLogRetention::new(ChannelPruner),
        true,
        token,
    )
    .await;
    run_round(&db, &queue, &scheduler, &retention, false, ROUND_LIMIT).await;

    let spans = exporter.get_finished_spans().unwrap();
    let rounds: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "calendar.sync_scheduler")
        .collect();
    let [pruning, plain] = rounds.as_slice() else {
        panic!("expected two scheduler rounds, got {spans:?}");
    };
    assert_eq!(pruning.parent_span_id, SpanId::INVALID);
    assert_eq!(plain.parent_span_id, SpanId::INVALID);
    assert_ne!(
        pruning.span_context.trace_id(),
        plain.span_context.trace_id()
    );

    assert_eq!(attribute(pruning, "scheduled").as_deref(), Some("3"));
    assert_eq!(attribute(pruning, "reaped").as_deref(), Some("1"));
    assert_eq!(attribute(pruning, "published").as_deref(), Some("0"));
    assert_eq!(attribute(pruning, "outbox_depth").as_deref(), Some("0"));
    assert_eq!(
        attribute(pruning, "oldest_armed_seconds").as_deref(),
        Some("0")
    );
    assert_eq!(attribute(pruning, "pruned").as_deref(), Some("7"));
    assert_eq!(attribute(plain, "pruned"), None);
    assert_eq!(attribute(pruning, "disabled").as_deref(), Some("2"));
    assert_eq!(attribute(plain, "disabled"), None);

    let drains: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "drain_calendar")
        .collect();
    assert_eq!(drains.len(), 2);
    assert_eq!(
        drains[0].span_context.trace_id(),
        pruning.span_context.trace_id()
    );
    assert_eq!(drains[0].parent_span_id, pruning.span_context.span_id());
}

#[test]
fn a_channel_prune_backlog_continues_a_round_interval_later() {
    let now = tokio::time::Instant::now();

    assert_eq!(next_channel_prune(now, true), now + ROUND_INTERVAL);
    assert_eq!(
        next_channel_prune(now, false),
        now + CHANGE_LOG_RETENTION_INTERVAL
    );
}

/// A round small enough to fill with a handful of accounts.
const TEST_ROUND_LIMIT: usize = 50;

/// More routine accounts than one round publishes, so their re-arms alone
/// would fill every round.
const ROUTINE_ACCOUNTS: usize = 60;

/// An SQS endpoint that accepts every message, sent alone or in a batch.
async fn accepting_queue() -> CalendarBackfillQueueClient {
    async fn accept(headers: HeaderMap, body: Bytes) -> Response {
        let target = headers
            .get("x-amz-target")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let reply = match target {
            "AmazonSQS.SendMessageBatch" => {
                let successful: Vec<Value> = request["Entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|entry| json!({ "Id": entry["Id"], "MessageId": entry["Id"], "MD5OfMessageBody": "" }))
                    .collect();
                json!({ "Successful": successful, "Failed": [] })
            }
            _ => json!({ "MessageId": Uuid::now_v7().to_string() }),
        };
        (
            [("content-type", "application/x-amz-json-1.0")],
            reply.to_string(),
        )
            .into_response()
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, axum::Router::new().fallback(accept))
            .await
            .unwrap();
    });
    let config = aws_sdk_sqs::Config::builder()
        .behavior_version(aws_sdk_sqs::config::BehaviorVersion::latest())
        .region(aws_sdk_sqs::config::Region::new("us-east-1"))
        .credentials_provider(aws_sdk_sqs::config::Credentials::new(
            "test",
            "test",
            None,
            None,
            "calendar-outbox-test",
        ))
        .endpoint_url(&endpoint)
        .build();
    CalendarBackfillQueueClient::new(
        aws_sdk_sqs::Client::from_conf(config),
        format!("{endpoint}/000000000000/calendar-backfill"),
    )
}

/// Connect a Google inbox with calendar access, as consent does: its first
/// import's job and outbox row, waiting for the drain. Returns the job id.
async fn connect_google_inbox(db: &PgPool) -> Uuid {
    let link_id = Uuid::now_v7();
    let owner_id = format!("macro|outbox-{link_id}@example.com");
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
        VALUES ($1, $2, $2, $3, 'GMAIL')
        "#,
        link_id,
        owner_id,
        format!("outbox-{link_id}@example.com"),
    )
    .execute(db)
    .await
    .unwrap();
    let grant = PgCalendarRepository::new(db.clone())
        .apply_google_grant(
            link_id,
            GoogleScopeSet::parse(&GOOGLE_CALENDAR_SCOPES.join(" ")),
            CalendarGrantIntent::CalendarRequested,
        )
        .await
        .unwrap();
    grant.jobs[0].id
}

/// Stand in for the backfill workers: every job whose delivery went out syncs
/// at once and is due again by the next round.
async fn finish_delivered_syncs(db: &PgPool) {
    sqlx::query!(
        r#"
        WITH finished AS (
            UPDATE calendar_backfill_jobs job
            SET status = 'complete', completed_at = now(), updated_at = now()
            FROM calendar_sync_outbox outbox
            WHERE outbox.backfill_job_id = job.id
              AND outbox.published_at IS NOT NULL
              AND job.status = 'pending'
            RETURNING job.account_id
        )
        UPDATE calendar_accounts account
        SET sync_status = 'ready', last_synced_at = now() - interval '10 minutes'
        FROM finished
        WHERE account.id = finished.account_id
        "#,
    )
    .execute(db)
    .await
    .unwrap();
}

async fn published_jobs(db: &PgPool) -> HashSet<Uuid> {
    sqlx::query_scalar!(
        "SELECT backfill_job_id FROM calendar_sync_outbox WHERE published_at IS NOT NULL"
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .collect()
}

/// Routine re-syncs of older accounts re-arm faster than one round publishes.
/// A newly connected inbox's first import still goes out in the next round,
/// and every routine row within one cycle, however new its account.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rearmed_routine_syncs_never_starve_a_newer_row(db: PgPool) {
    let queue = accepting_queue().await;
    let scheduler = GoogleCalendarSyncScheduler::new(PgCalendarRepository::new(db.clone()));
    let retention = CalendarChangeLogRetention::new(Pruner);

    let mut routine = Vec::with_capacity(ROUTINE_ACCOUNTS);
    for _ in 0..ROUTINE_ACCOUNTS {
        routine.push(connect_google_inbox(&db).await);
    }
    sqlx::query!("UPDATE calendar_sync_outbox SET published_at = now()")
        .execute(&db)
        .await
        .unwrap();
    finish_delivered_syncs(&db).await;
    let first_import = connect_google_inbox(&db).await;

    assert!(
        run_round(&db, &queue, &scheduler, &retention, false, TEST_ROUND_LIMIT).await,
        "a round that publishes its limit starts the next one at once"
    );
    let mut published = published_jobs(&db).await;
    assert!(
        published.contains(&first_import),
        "the first import waits behind routine re-syncs"
    );
    let backlog = outbox_backlog(&db).await.unwrap();
    assert_eq!(
        backlog.depth,
        (ROUTINE_ACCOUNTS + 1 - TEST_ROUND_LIMIT) as i64
    );
    finish_delivered_syncs(&db).await;

    run_round(&db, &queue, &scheduler, &retention, false, TEST_ROUND_LIMIT).await;
    published.extend(published_jobs(&db).await);
    let starved = routine
        .iter()
        .filter(|job| !published.contains(job))
        .count();
    assert_eq!(starved, 0, "routine syncs left waiting past one cycle");
}
