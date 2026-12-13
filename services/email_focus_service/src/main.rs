#![recursion_limit = "256"]
//! Classifies email threads for the Focus view.
//!
//! Reads `macro.email` for new and sent messages, asks Jev about each signal
//! thread and key mail in an inbox in the Focus rollout (the
//! `enable-email-focus` flag of its owner or of a user it is linked to, for
//! someone who used Macro in the last week) with the owner's stored memory
//! as context, asks the agent harness for the day a thread that can be in
//! Focus is due, stores both in `email_thread_focus`, and tells the inbox's
//! readers through the connection gateway. When new mail's thread needs a
//! reply, it asks the email service to draft one ahead of time for the owner
//! (`outbound::ahead_drafts`), which drafts only for owners who turned that
//! on. Every minute it looks for inboxes
//! that joined the rollout and fills them from the last window of mail; an
//! hourly sweep catches what the event stream missed. Backfills and sweeps
//! keep to a TypeSafe token budget and slow down when TypeSafe pushes back;
//! new mail never waits on it. Its rollout numbers (cost, failures, delays)
//! go to CloudWatch as `Macro/EmailFocus` once a minute.

mod config;
mod metrics;
#[cfg(test)]
mod test_support;
mod inbound {
    pub mod backfill;
    pub mod kafka_consumer;
    pub mod sweep;
}
mod outbound {
    pub mod active_enrollment;
    pub mod ahead_drafts;
    pub mod cloudwatch_metrics;
    pub mod flag_enrollment;
    pub mod gateway_notifier;
    pub mod harness_due_dates;
    pub mod jev_classifier;
    pub mod memory_profile;
    pub mod metered;
    pub mod paced;
    pub mod token_budget;
}

use std::{sync::Arc, time::Duration};

use activity_outbound::pg_activity_repo::PgActivityRepo;
use calendar_events_core::service::CalendarService;
use calendar_events_outbound::pg::PgCalendarRepository;
use connection_gateway_client::ConnectionGatewayClient;
use email_service_rpc::client::EmailRpcClient;
use feature_flags_outbound::LocalFeatureFlags;
use macro_entrypoint::{MacroEntrypoint, shutdown_signal};
use memory_outbound::pg_memory_repo::PgMemoryRepo;
use rootcause::Report;
use service_urls::{
    AgentHarnessServiceUrl, ConnectionGatewayUrl, EmailServiceRpcIdentity, EmailServiceRpcUrl,
    TypesafeApiUrl,
};
use sqlx::postgres::PgPoolOptions;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use {::jev_classifier_core::JevClassifier, ::jev_classifier_outbound::SystemOneJev};
use {email_core::focus::FocusService, email_outbound::FocusPgRepository};

use crate::{
    config::Config,
    inbound::{backfill::run_backfills, kafka_consumer::run_focus_consumer, sweep::run_sweeps},
    metrics::{FocusMetrics, Metric, run_publisher},
    outbound::{
        active_enrollment::ActiveEnrollment,
        ahead_drafts::{AheadDrafts, AheadRollout, DRAFT_REPLY_FLAG},
        cloudwatch_metrics::CloudWatchMetrics,
        flag_enrollment::{EMAIL_FOCUS_FLAG, FlagEnrollment},
        gateway_notifier::{CoalescingNotifier, GatewayDelivery},
        harness_due_dates::HarnessDueDates,
        jev_classifier::{self, JevFocusClassifier},
        memory_profile::MemoryProfiles,
        metered::{MeteredClassifier, MeteredRecorder, Prices, TimedStore},
        paced::{PacedClassifier, SpendingRecorder},
        token_budget::{Rates, TokenBudget},
    },
};

/// Longest a poll of the flag definitions takes, as PostHog's SDKs allow. A
/// poll holds up the flag checks waiting on it (classifications and looks)
/// once every 5 minutes, or every 30 seconds while PostHog fails; checks
/// between polls make no request.
const FLAG_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest window of mail the worker classifies, as the Focus list reads.
const MAX_WINDOW_DAYS: u16 = 90;
/// MacroDB connections the worker holds at most. New mail (16 threads at
/// once), backfills (16 threads), the rollout look (16 inboxes) and the
/// hourly sweep share them; 5 timed out when a sweep ran during a backfill.
/// The worker runs as one task, so this costs MacroDB at most 15 connections
/// (30 while a deploy overlaps two).
const DB_MAX_CONNECTIONS: u32 = 15;

#[tokio::main]
async fn main() -> Result<(), Report> {
    let config = Config::from_env()?;
    MacroEntrypoint::new(config.environment).init();
    let internal_rpc_credentials = macro_rpc::tls::InternalRpcCredentials::load()?;
    // Report our certificate's expiry for as long as this process runs.
    let _internal_rpc_certificate_expiry =
        macro_rpc::tls::report_certificate_expiry(&internal_rpc_credentials.certificate_pem)?;
    let enforcement = ai_usage_outbound::config::load_ai_usage_enforcement()?;

    let flag_settings = feature_flags_outbound::FlagSettings::new(
        config.feature_flags_source,
        config.feature_flags_refresh_secs,
        config.environment,
    )?;
    // Evaluated locally: PostHog bills each remote flag read, and the worker
    // checks an owner for every email event and each backfill look.
    let flags = LocalFeatureFlags::new(
        &flag_settings,
        config.posthog_api_key.as_ref(),
        config
            .posthog_feature_flags_secure_api_key
            .as_ref()
            .to_owned(),
        &[EMAIL_FOCUS_FLAG],
        FLAG_TIMEOUT,
    )?;
    let provider = config
        .typesafe_api_key
        .value()
        .map(|api_key| -> Result<_, Report> {
            let url = TypesafeApiUrl::new()?;
            Ok(SystemOneJev::typesafe_at(api_key, url.as_ref())?)
        })
        .transpose()?;
    let Some(provider) = provider else {
        // Off until configured; stay up so the deployment stays healthy.
        tracing::warn!("email focus is off: set TYPESAFE_API_KEY");
        shutdown_signal().await;
        return Ok(());
    };

    let db = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(DB_MAX_CONNECTIONS)
        .connect(config.macro_db_url.as_ref())
        .await?;
    let shutdown = CancellationToken::new();
    let metrics = FocusMetrics::new(shutdown.clone());
    metrics.add(Metric::WorkerStarts, 1.0);
    let prices = Arc::new(Prices::from_db(db.clone()));
    // Read before the first classification, so its cost is counted from the
    // start; a failed read is tried again with the next.
    prices.load(jev_classifier::MODEL).await;
    let notifications = TaskTracker::new();
    let gateway = ConnectionGatewayClient::new(
        config.internal_api_key.to_string(),
        ConnectionGatewayUrl::new()?.to_string(),
    );
    let activity = PgActivityRepo::new(db.clone());
    // Shared by every Jev call, so backfills and sweeps keep inside
    // TypeSafe's rate limits with live mail taking what it needs.
    let budget = Arc::new(TokenBudget::new(Rates::default()));
    let service = Arc::new(FocusService::new(
        TimedStore::new(FocusPgRepository(db.clone()), metrics.clone()),
        MemoryProfiles::new(
            PgMemoryRepo::new(db.clone()),
            CalendarService::new(PgCalendarRepository::new(db.clone())),
        ),
        MeteredClassifier::new(
            PacedClassifier::new(
                JevFocusClassifier::new(JevClassifier::new(
                    provider,
                    Arc::new(SpendingRecorder::new(
                        Arc::new(MeteredRecorder::new(
                            ai_usage_outbound::composition::pg_recorder_with_enforcement(
                                db.clone(),
                                enforcement,
                            ),
                            metrics.clone(),
                            Arc::clone(&prices),
                        )),
                        Arc::clone(&budget),
                    )),
                )),
                budget,
                metrics.clone(),
            ),
            metrics.clone(),
        ),
        CoalescingNotifier::new(
            GatewayDelivery::new(gateway, db),
            notifications.clone(),
            shutdown.clone(),
        ),
        HarnessDueDates::new(
            AgentHarnessServiceUrl::new()?.as_ref(),
            config.internal_api_key.as_ref(),
            metrics.clone(),
            prices,
        )?,
        ActiveEnrollment::new(
            FlagEnrollment::new(flags),
            activity,
            chrono::Duration::days(i64::from(config.focus_active_days.max(1))),
            Duration::from_secs(config.focus_activity_cache_secs),
        ),
    ));
    // The Focus list reads at most 90 days; a longer window would only make
    // every stale-thread page scan the whole thread table.
    let window_days = config.focus_window_days.clamp(1, MAX_WINDOW_DAYS);
    tracing::info!(window_days, "email focus worker started");

    // Publishing runs apart from the loops below, so a loop's error still
    // ends with the last batch published: a crash loop shows in the restarts.
    // Started after every step that can fail, which can then return without
    // stranding it; a failure before here shows only in ECS's stopped tasks.
    let publishing = TaskTracker::new();
    publishing.spawn(run_publisher(
        metrics.clone(),
        CloudWatchMetrics::new(config.environment).await,
        shutdown.clone(),
    ));
    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            shutdown_signal().await;
            shutdown.cancel();
        }
    });
    let brokers = config.kafka_brokers.to_string();
    // Drafts asked for ahead of time finish or stop with the worker.
    let ahead_drafts = TaskTracker::new();
    let ahead_rollout = AheadRollout::Flagged(LocalFeatureFlags::new(
        &flag_settings,
        config.posthog_api_key.as_ref(),
        config
            .posthog_feature_flags_secure_api_key
            .as_ref()
            .to_owned(),
        &[DRAFT_REPLY_FLAG],
        FLAG_TIMEOUT,
    )?);
    let email_rpc = EmailRpcClient::connect(
        &EmailServiceRpcUrl::new()?,
        &EmailServiceRpcIdentity::new()?,
        &internal_rpc_credentials,
    )?;
    let ahead = AheadDrafts::new(
        email_rpc,
        ahead_rollout,
        ahead_drafts.clone(),
        shutdown.clone(),
    );
    let consumer = run_focus_consumer(
        &brokers,
        Arc::clone(&service),
        ahead,
        metrics.clone(),
        shutdown.clone(),
    );
    let backfills = run_backfills(
        Arc::clone(&service),
        window_days,
        metrics.clone(),
        shutdown.clone(),
    );
    let sweeps = run_sweeps(
        service,
        // A zero interval would panic the timer.
        Duration::from_secs(config.focus_sweep_interval_secs.max(60)),
        window_days,
        metrics,
        shutdown.clone(),
    );
    // Any loop ending with an error stops the worker so it restarts fresh.
    let result = tokio::try_join!(consumer, backfills, sweeps).map(|_| ());
    shutdown.cancel();
    notifications.close();
    notifications.wait().await;
    ahead_drafts.close();
    ahead_drafts.wait().await;
    publishing.close();
    publishing.wait().await;
    result
}
