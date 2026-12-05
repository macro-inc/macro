//! Agent mailboxes: the service, mail arrivals, and their adapters.

use std::sync::Arc;
use std::time::Duration;

use agent_credentials::rollout::PgAgentCreators;
use agent_mailbox::domain::admin::MailboxAdmin;
use agent_mailbox::domain::arrivals::MailArrivals;
use agent_mailbox::domain::models::{WalkOutcome, WalkRound};
use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::domain::snapshots::MailSnapshots;
use agent_mailbox::inbound::webhook::webhook_url;
use agent_mailbox::outbound::broker::BrokerMailEvents;
use agent_mailbox::outbound::computer_wake::ComputerWakes;
use agent_mailbox::outbound::deadsimple::webhooks::{EnsureWebhookError, EnsuredWebhook};
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple, MailboxOwner};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository, PgMailSnapshots};
use agent_mailbox::outbound::rollout::CreatorRollout;
use anyhow::Context;
use computer_wake_client::ComputerWakeClient;
use feature_flags::outbound::posthog::PostHogFeatureFlags;
use macro_env::Environment;
use macro_service_urls::{AgentHarnessServiceUrl, DeadSimpleApiUrl, EmailServiceUrl};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::api::context::EmailEventBroker;
use crate::config::Config;

pub(crate) type AgentMailboxSvc = AgentMailboxService<
    PgAgentMailboxRepository,
    DeadSimple,
    PgAgentDirectory,
    CreatorRollout<PgAgentCreators, PostHogFeatureFlags>,
    BrokerMailEvents<EmailEventBroker>,
>;

pub(crate) type MailSnapshotsSvc =
    MailSnapshots<Arc<AgentMailboxSvc>, PgMailSnapshots, PgMailSnapshots>;

pub(crate) type MailArrivalsSvc = MailArrivals<
    PgAgentMailboxRepository,
    DeadSimple,
    BrokerMailEvents<EmailEventBroker>,
    ComputerWakes,
    BrokerMailEvents<EmailEventBroker>,
>;

/// How often a webhook check startup could not finish is tried again.
const WEBHOOK_RETRY_EVERY: Duration = Duration::from_secs(60);

/// How often the relay looks for received mail to publish and wake for,
/// and for queued sends that are due.
const RELAY_EVERY: Duration = Duration::from_secs(2);
/// How often the walker looks for mailboxes never walked into the index.
const WALK_EVERY: Duration = Duration::from_secs(30);
/// How often the reconciler makes missing mailboxes and releases those of
/// agents no longer seated.
const RECONCILE_EVERY: Duration = Duration::from_secs(30);
/// Most mailboxes one walker round walks.
const WALKS_PER_ROUND: u8 = 10;

/// The agent mailbox service over the configured provider key. An agent's
/// mailbox follows `enable-agent-teammates` for its creator; without a
/// PostHog key (`flags` is `None`) every agent's mailbox is off. Index
/// changes are published as `mail.changed` hints through `broker`.
pub(crate) fn agent_mailboxes(
    config: &Config,
    db: sqlx::PgPool,
    flags: Option<PostHogFeatureFlags>,
    broker: EmailEventBroker,
) -> anyhow::Result<AgentMailboxSvc> {
    let api_key = ApiKey::new(config.deadsimple_api_key.as_ref().to_owned());

    let base_url = DeadSimpleApiUrl::new()?;
    let vendor_mode = DeadSimple::vendor_mode(base_url.as_str());
    tracing::info!(
        agent_mailbox.vendor_mode = ?vendor_mode,
        "agent mailboxes composed"
    );
    let provider = DeadSimple::new(
        base_url.as_str(),
        api_key,
        MailboxOwner::of(config.environment),
    )
    .context("could not build the deadsimple.email client")?;

    Ok(AgentMailboxService::new(
        PgAgentMailboxRepository::new(db.clone()),
        provider,
        PgAgentDirectory::new(db.clone()),
        CreatorRollout::new(PgAgentCreators::new(db), flags),
        BrokerMailEvents::new(broker),
        vendor_mode,
    ))
}

/// Snapshots of agent mail for channel cards, read from the agents' own
/// mailboxes through `mailboxes`.
pub(crate) fn mail_snapshots(
    mailboxes: Arc<AgentMailboxSvc>,
    db: sqlx::PgPool,
) -> MailSnapshotsSvc {
    MailSnapshots::new(
        mailboxes,
        PgMailSnapshots::new(db.clone()),
        PgMailSnapshots::new(db),
    )
}

/// The operator's `mail` commands (the teammates control plane's `mail`
/// area, `POST /internal/admin/mail`) over this environment's mailboxes and
/// the provider account.
pub(crate) type MailAdminSvc = MailboxAdmin<Arc<AgentMailboxSvc>, DeadSimple>;

/// The mail admin over `mailboxes` and its own client of the provider.
pub(crate) fn mail_admin(
    config: &Config,
    mailboxes: Arc<AgentMailboxSvc>,
) -> anyhow::Result<MailAdminSvc> {
    let owner = MailboxOwner::of(config.environment);
    let environment = owner.environment().to_owned();
    let provider = DeadSimple::new(
        DeadSimpleApiUrl::new()?.as_str(),
        ApiKey::new(config.deadsimple_api_key.as_ref().to_owned()),
        owner,
    )
    .context("could not build the deadsimple.email client")?;
    Ok(MailboxAdmin::new(mailboxes, provider, environment))
}

/// What a webhook check found, as its span records it.
#[derive(Clone, Copy, Debug, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum WebhookCheckOutcome {
    Delivering,
    TurnedBackOn,
    Missing,
    NotAccountWide,
    ProviderUnreachable,
}

/// The provider's account-wide webhook to this environment's email_service,
/// to check.
pub(crate) struct WebhookCheck {
    provider: DeadSimple,
    url: String,
}

impl WebhookCheck {
    /// Make sure the webhook delivers, turning it back on if the provider
    /// turned it off.
    #[tracing::instrument(
        name = "agent_mailbox.ensure_webhook",
        skip_all,
        fields(provider.webhook_id = tracing::field::Empty, outcome = tracing::field::Empty),
        err
    )]
    async fn run(&self) -> Result<(), EnsureWebhookError> {
        let span = tracing::Span::current();
        let ensured = self.provider.ensure_mail_received_webhook(&self.url).await;
        let outcome = match &ensured {
            Ok((_, EnsuredWebhook::Delivering)) => WebhookCheckOutcome::Delivering,
            Ok((_, EnsuredWebhook::TurnedBackOn)) => WebhookCheckOutcome::TurnedBackOn,
            Err(EnsureWebhookError::Missing { .. }) => WebhookCheckOutcome::Missing,
            Err(EnsureWebhookError::NotAccountWide { .. }) => WebhookCheckOutcome::NotAccountWide,
            Err(EnsureWebhookError::Provider(_)) => WebhookCheckOutcome::ProviderUnreachable,
        };
        span.record("outcome", outcome.as_ref());
        let (webhook, ensured) = ensured?;
        span.record("provider.webhook_id", webhook.webhook_id.as_str());
        if ensured == EnsuredWebhook::TurnedBackOn {
            tracing::warn!("the provider had turned the agent mail webhook off; turned it back on");
        }
        Ok(())
    }
}

/// Make sure the provider's account-wide webhook to this environment's
/// email_service delivers, turning it back on if the provider turned it off,
/// so a deploy is all an environment needs once it is registered. Fails
/// startup when the webhook is missing or not account-wide (register it with
/// `tooling/scripts/register-deadsimple-webhook.sh`). When the provider
/// can't be reached, startup goes on without the mail provider and the
/// returned check is retried by [`spawn_webhook_retry`], failing with an
/// error each time, so a provider outage never stops email_service starting.
///
/// Not on a local stack: the provider can't reach a local URL, and the
/// fake vendor registers its own webhook to the stack.
pub(crate) async fn ensure_webhook(config: &Config) -> anyhow::Result<Option<WebhookCheck>> {
    if matches!(config.environment, Environment::Local) {
        tracing::info!("local stack: the agent mail webhook is the fake vendor's");
        return Ok(None);
    }
    let check = WebhookCheck {
        provider: DeadSimple::new(
            DeadSimpleApiUrl::new()?.as_str(),
            ApiKey::new(config.deadsimple_api_key.as_ref().to_owned()),
            MailboxOwner::of(config.environment),
        )
        .context("could not build the deadsimple.email client")?,
        url: webhook_url(EmailServiceUrl::new()?.as_str()),
    };
    match check.run().await {
        Ok(()) => Ok(None),
        Err(EnsureWebhookError::Provider(_)) => Ok(Some(check)),
        Err(error) => Err(error).context("the agent mail webhook does not deliver"),
    }
}

/// Retry a webhook check startup could not finish every
/// [`WEBHOOK_RETRY_EVERY`] until it succeeds or `cancel`; each try is its
/// own `agent_mailbox.ensure_webhook` span, and a failed one an error.
pub(crate) fn spawn_webhook_retry(
    check: WebhookCheck,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    tracker.spawn(async move {
        let mut retry = tokio::time::interval(WEBHOOK_RETRY_EVERY);
        retry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // The first tick is now; startup has just tried.
        retry.tick().await;
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = retry.tick() => {
                    if check.run().await.is_ok() {
                        break;
                    }
                }
            }
        }
    });
}

/// Mail arrivals: the provider's webhook records mail (a `mail.changed`
/// hint), the relay publishes `mail.received` and wakes the agent's computer.
pub(crate) fn mail_arrivals(
    config: &Config,
    db: sqlx::PgPool,
    broker: EmailEventBroker,
) -> anyhow::Result<MailArrivalsSvc> {
    let provider = DeadSimple::new(
        DeadSimpleApiUrl::new()?.as_str(),
        ApiKey::new(config.deadsimple_api_key.as_ref().to_owned()),
        MailboxOwner::of(config.environment),
    )
    .context("could not build the deadsimple.email client")?;
    let wakes = ComputerWakeClient::new(
        &AgentHarnessServiceUrl::new()?,
        config.internal_api_key.as_ref(),
    )
    .context("could not build the computer wake client")?;

    Ok(MailArrivals::new(
        PgAgentMailboxRepository::new(db),
        provider,
        BrokerMailEvents::new(broker.clone()),
        ComputerWakes::new(wakes),
        BrokerMailEvents::new(broker),
    ))
}

/// Relay received mail and send queued sends that are due, every
/// [`RELAY_EVERY`] until `cancel`. A round opens no span of its own (it runs
/// every two seconds, mostly with nothing due); each relayed message joins
/// the trace of the delivery that noticed it, each queued send gets a span of
/// its own, and a failed round is logged.
pub(crate) fn spawn_relay(
    arrivals: Arc<MailArrivalsSvc>,
    mailboxes: Arc<AgentMailboxSvc>,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    spawn_every(tracker, cancel, RELAY_EVERY, move || {
        let arrivals = arrivals.clone();
        let mailboxes = mailboxes.clone();
        async move {
            if let Err(error) = arrivals.relay().await {
                tracing::warn!(error = ?error, "agent mail relay round failed");
            }
            if let Err(error) = mailboxes.send_due().await {
                tracing::warn!(error = ?error, "agent mail queued send round failed");
            }
        }
    });
}

/// Walk every mailbox never walked into the index, checking every
/// [`WALK_EVERY`] until `cancel`: a round walks due mailboxes one after
/// another (up to [`WALKS_PER_ROUND`]), each in a span of its own that logs
/// its failure, and stops at the first failure, which is retried after its
/// lease.
pub(crate) fn spawn_walker(
    mailboxes: Arc<AgentMailboxSvc>,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    spawn_every(tracker, cancel, WALK_EVERY, move || {
        let mailboxes = mailboxes.clone();
        async move {
            for _ in 0..WALKS_PER_ROUND {
                match mailboxes.walk_next().await {
                    Ok(WalkRound::Walked(outcome)) if outcome != WalkOutcome::Failed => {}
                    Ok(WalkRound::Walked(_) | WalkRound::NothingDue) => break,
                    Err(error) => {
                        tracing::warn!(error = ?error, "could not claim an agent mailbox to walk");
                        break;
                    }
                }
            }
        }
    });
}

/// Every [`RECONCILE_EVERY`] until `cancel`, make the mailbox of every
/// seated agent teammate without one and release those of agents no longer
/// seated ([`AgentMailboxSvc::reconcile`]). Each agent it touches is a span
/// of its own; a failed round is logged.
pub(crate) fn spawn_reconciler(
    mailboxes: Arc<AgentMailboxSvc>,
    tracker: &TaskTracker,
    cancel: CancellationToken,
) {
    spawn_every(tracker, cancel, RECONCILE_EVERY, move || {
        let mailboxes = mailboxes.clone();
        async move {
            if let Err(error) = mailboxes.reconcile().await {
                tracing::warn!(error = ?error, "agent mailbox reconcile round failed");
            }
        }
    });
}

/// Run `round` every `every`, the first now, until `cancel`. A round that
/// overruns delays the next rather than bunching them; `cancel` waits for a
/// round in progress. The loop opens no span: a round opens its own where it
/// needs one.
fn spawn_every<Round, RoundFuture>(
    tracker: &TaskTracker,
    cancel: CancellationToken,
    every: Duration,
    mut round: Round,
) where
    Round: FnMut() -> RoundFuture + Send + 'static,
    RoundFuture: Future<Output = ()> + Send,
{
    tracker.spawn(async move {
        let mut ticks = tokio::time::interval(every);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                _ = ticks.tick() => round().await,
            }
        }
    });
}
