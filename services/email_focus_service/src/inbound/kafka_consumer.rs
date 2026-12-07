//! Classify a thread whenever mail arrives in it or its owner sends a reply.
//! A send also makes due the Focus checks of threads from the people written
//! to, queued as its own work so nothing that comes after it replaces it.
//!
//! Every email event on the platform passes through here, so the consumer
//! hands each thread to the Focus service, which drops inboxes whose owner is
//! outside the Focus rollout after a single-row read and a flag check evaluated in memory.
//! Up to [`MAX_CONCURRENT_CLASSIFICATIONS`] threads run side by side, so a slow
//! classifier call delays only its own thread; with every slot taken the
//! consumer stops reading until one frees.
//!
//! The consumer commits how far it has read about once a second, counting an
//! event as read once it is handed off, not when its classification ends. So
//! when a worker dies or a rebalance moves its partitions, the next reader
//! replays at most the last second of events, and one in flight then is lost
//! like any failed classification. The backfill and the sweep that run when
//! the worker starts pick those up, newest first. A recheck runs to its end
//! even then, on a task a stopping worker waits for, since nothing else makes
//! its checks due before they expire; only a worker that dies mid-recheck
//! loses one.
//!
//! A consumer that has held no partition for [`UNASSIGNED_LIMIT`] stops the
//! worker, which then restarts with a new client. librdkafka revokes every
//! partition when its group session times out, as in a broker outage, and a
//! client that then cannot find the group's coordinator again never rejoins;
//! the worker has no other health check to replace it.

use std::{future::Future, pin::pin, sync::Arc, time::Duration};

use chrono::Utc;
use kafka_util::{GroupName, InitialOffset, KafkaEventConsumer, Prefetch};
use macro_event_broker_core::{
    MacroEvent as _, MacroEventCollection as _, MacroEventConsumerService,
};
use macro_event_broker_inbound::kafka_event_consumer::KafkaConsumerAdapter;
use macro_user_id::user_id::MacroUserIdStr;
use rdkafka::{Message as _, Offset, TopicPartitionList, consumer::CommitMode};
use rootcause::Report;
use tokio::time::MissedTickBehavior;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::{Instrument as _, field::Empty};
use uuid::Uuid;
use {
    email_core::events::EmailMacroEvent, email_core::events::EmailTopicEvent,
    email_core::focus::ClassifyOutcome, email_core::focus::DueDateExtractor,
    email_core::focus::FocusClassifier, email_core::focus::FocusEnrollment,
    email_core::focus::FocusNotifier, email_core::focus::FocusService,
    email_core::focus::FocusStore, email_core::focus::ProfileSource,
};

use self::classifications::Classifications;
use crate::metrics::{FocusMetrics, Metric};
use crate::outbound::ahead_drafts::AheadDrafts;

mod classifications;
#[cfg(test)]
mod test;

macro_event_broker_core::declare_topics!(FocusEvent: EmailMacroEvent);

type FocusConsumer =
    MacroEventConsumerService<FocusEvent, KafkaConsumerAdapter<EmailFocusGroup, FocusEvent>>;

struct EmailFocusGroup;

impl GroupName for EmailFocusGroup {
    const GROUP_NAME: &'static str = "email-focus";
    // The sweep covers mail from before the group existed; never replay the topic.
    const INITIAL_OFFSET: InitialOffset = InitialOffset::Latest;
    // With librdkafka's defaults a consumer behind on `macro.email` queues up
    // to 100,000 records ahead of the loop, which takes one at a time, so a
    // short queue keeps it fed.
    const PREFETCH: Prefetch = Prefetch::Bounded {
        records: 100,
        partition_bytes: 64 * 1024,
    };
}

/// The thread an event touches, when the event can change the thread's Focus.
fn thread_to_classify(event: &EmailTopicEvent) -> Option<Uuid> {
    match event {
        EmailTopicEvent::MessageReceived(message) if !message.is_spam_or_trash => {
            Some(message.thread_id)
        }
        // The owner's reply clears "reply needed" and can open a follow-up.
        EmailTopicEvent::MessageSent(message) => Some(message.thread_id),
        _ => None,
    }
}

/// The owner's send: threads from the people written to can now be from a
/// recent contact, so their checks are made due.
#[derive(Debug, PartialEq, Eq)]
struct Recheck {
    /// The sent message. It keys the recheck in the queue, so a later event
    /// for the same thread never takes its place.
    message_id: Uuid,
    thread_id: Uuid,
    link_id: Uuid,
    recipients: Vec<String>,
}

/// The recheck an event asks for, if any.
fn recheck_for(event: &EmailTopicEvent) -> Option<Recheck> {
    match event {
        EmailTopicEvent::MessageSent(message) => Some(Recheck {
            message_id: message.message_id,
            thread_id: message.thread_id,
            link_id: message.link_id,
            recipients: message
                .to_emails
                .iter()
                .chain(&message.cc_emails)
                .cloned()
                .collect(),
        }),
        _ => None,
    }
}

/// What one queued unit of work does.
enum FocusWork {
    Classify(Uuid),
    Recheck(Recheck),
}

/// The owner of the inbox an incoming message reached, for a draft written
/// ahead of time when Focus finds it needs a reply. Replies never need one.
fn owner_of_incoming(event: &EmailTopicEvent) -> Option<MacroUserIdStr<'static>> {
    match event {
        EmailTopicEvent::MessageReceived(message) if !message.is_spam_or_trash => {
            Some(message.owner.clone())
        }
        _ => None,
    }
}

/// Whether a classification asks for a draft written ahead of time: new
/// mail Focus keeps that waits on the owner's reply. A re-decision is the same
/// message, and a thread outside Focus is outside the setting.
fn drafts_ahead(outcome: &ClassifyOutcome) -> bool {
    matches!(outcome, ClassifyOutcome::Classified(verdict) if verdict.is_focus && verdict.needs_reply)
}

/// Threads classified at once. Each holds at most one thread's recent mail in
/// memory and a classifier call that its own deadline bounds.
const MAX_CONCURRENT_CLASSIFICATIONS: usize = 16;

/// How often the consumer commits how far it has read. Committing every event
/// queued one commit request per event in librdkafka whenever the consumer
/// read faster than the broker acknowledged commits, as it does working
/// through a backlog, until the worker ran out of memory.
const COMMIT_INTERVAL: Duration = Duration::from_secs(1);

/// How long the consumer may hold no partition before the worker stops, so it
/// restarts. The group's one member holds all of `macro.email`'s partitions
/// (two members share them during a deploy), and joining takes seconds, so a
/// member without partitions this long has lost its group. More members than
/// partitions would leave one idle and restarting.
const UNASSIGNED_LIMIT: Duration = Duration::from_secs(5 * 60);

/// How often the consumer reads whether it holds partitions.
const ASSIGNMENT_CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// Resolves once `assigned_partitions` has read 0 on every check for
/// [`UNASSIGNED_LIMIT`], with how long that was. A read that fails ends no
/// run of empty reads, nor starts one.
async fn lost_group(mut assigned_partitions: impl FnMut() -> Result<usize, Report>) -> Duration {
    let mut checks = tokio::time::interval(ASSIGNMENT_CHECK_INTERVAL);
    checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut unassigned_since = None;
    loop {
        // When the check ran, not when it was due: a busy loop can poll it late.
        checks.tick().await;
        let now = tokio::time::Instant::now();
        match assigned_partitions() {
            Ok(0) => {
                let unassigned_for = now - *unassigned_since.get_or_insert(now);
                if unassigned_for >= UNASSIGNED_LIMIT {
                    return unassigned_for;
                }
            }
            Ok(_) => unassigned_since = None,
            Err(error) => tracing::warn!(error = ?error, "kafka assignment error"),
        }
    }
}

/// Start committing each assigned partition's position: one past the last
/// event the loop received there. Partitions nothing was received from yet are
/// skipped. Whether the commit was handed to librdkafka; closing the consumer
/// waits for the commits it holds.
fn commit_read(consumer: &FocusConsumer) -> bool {
    let read = match consumer.inner().position() {
        Ok(position) => position,
        Err(error) => {
            tracing::error!(error = ?error, "kafka position error");
            return false;
        }
    };
    let mut offsets = TopicPartitionList::with_capacity(read.count());
    for partition in read.elements() {
        if let Offset::Offset(offset) = partition.offset()
            && let Err(error) = offsets.add_partition_offset(
                partition.topic(),
                partition.partition(),
                Offset::Offset(offset),
            )
        {
            tracing::error!(error = ?error, "kafka offset error");
        }
    }
    if offsets.count() == 0 {
        return true;
    }
    match consumer.inner().commit_offsets(&offsets, CommitMode::Async) {
        Ok(()) => true,
        Err(error) => {
            tracing::error!(error = ?error, "kafka commit error");
            false
        }
    }
}

/// How long ago the event was published, by the Kafka record's timestamp.
fn event_age_ms(published_at_ms: Option<i64>) -> Option<i64> {
    published_at_ms.map(|published_at_ms| Utc::now().timestamp_millis() - published_at_ms)
}

/// Milliseconds as seconds, for a metric.
#[expect(
    clippy::cast_precision_loss,
    reason = "an event's age is far below 2^52 ms"
)]
fn seconds(ms: i64) -> f64 {
    ms as f64 / 1_000.0
}

fn outcome_name(outcome: &ClassifyOutcome) -> &'static str {
    match outcome {
        ClassifyOutcome::Classified(_) => "classified",
        ClassifyOutcome::Redecided(_) => "redecided",
        ClassifyOutcome::UpToDate => "up_to_date",
        ClassifyOutcome::Missing => "missing",
        ClassifyOutcome::NotSignal => "not_signal",
        ClassifyOutcome::NotEnabled => "not_enabled",
        ClassifyOutcome::Unavailable => "unavailable",
        ClassifyOutcome::Rejected => "rejected",
    }
}

async fn classify<S, P, C, N, D, E>(
    service: &FocusService<S, P, C, N, D, E>,
    thread_id: Uuid,
    owner: Option<MacroUserIdStr<'static>>,
    ahead: &AheadDrafts,
    published_at_ms: Option<i64>,
    metrics: &FocusMetrics,
) where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    let span = tracing::info_span!(
        "email_focus.classify",
        %thread_id,
        outcome = Empty,
        event_age_ms = Empty,
        otel.status_code = Empty,
        otel.status_description = Empty,
    );
    let result = service
        .classify_thread(thread_id)
        .instrument(span.clone())
        .await;
    let age_ms = event_age_ms(published_at_ms);
    span.record("event_age_ms", age_ms);
    let _in_span = span.enter();
    match result {
        Ok(outcome) => {
            span.record("outcome", outcome_name(&outcome));
            if let Some(owner) = owner
                && drafts_ahead(&outcome)
            {
                ahead.request(owner, thread_id);
            }
            match outcome {
                ClassifyOutcome::Classified(verdict) | ClassifyOutcome::Redecided(verdict) => {
                    if let Some(age_ms) = age_ms {
                        metrics.observe(Metric::EventToClassifiedSeconds, seconds(age_ms));
                    }
                    tracing::info!(
                        %thread_id,
                        is_focus = verdict.is_focus,
                        category = %verdict.category,
                        importance = verdict.importance,
                        "focus classified"
                    );
                }
                ClassifyOutcome::Unavailable | ClassifyOutcome::Rejected => {
                    tracing::warn!(%thread_id, ?outcome, "focus classification left for the sweep");
                }
                _ => tracing::debug!(%thread_id, ?outcome, "focus skipped"),
            }
        }
        Err(error) => {
            span.record("outcome", "failed");
            kafka_util::record_span_error(&span, "focus classification failed");
            tracing::warn!(%thread_id, error = ?error, "focus classification failed");
        }
    }
}

/// The owner wrote to `recipients`: make due the checks of their threads.
async fn recheck<S, P, C, N, D, E>(
    service: &FocusService<S, P, C, N, D, E>,
    Recheck {
        thread_id,
        link_id,
        recipients,
        ..
    }: Recheck,
) where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    // A failure leaves those threads to their checks' expiry.
    let _ = service
        .owner_wrote(thread_id, link_id, &recipients)
        .await
        .inspect_err(|error| tracing::warn!(error = ?error, "focus recheck failed"));
}

/// The work for one event: waiting for a slot, then classifying or
/// rechecking, in the event's trace. Nothing happens until it runs. A
/// recheck runs on a task of `rechecks`, so dropping the work doesn't end it.
#[expect(
    clippy::too_many_arguments,
    reason = "one event's work and what it runs on"
)]
fn classification<S, P, C, N, D, E>(
    service: Arc<FocusService<S, P, C, N, D, E>>,
    work: FocusWork,
    rechecks: TaskTracker,
    owner: Option<MacroUserIdStr<'static>>,
    ahead: AheadDrafts,
    published_at_ms: Option<i64>,
    metrics: FocusMetrics,
    event_span: tracing::Span,
) -> impl Future<Output = ()> + Send + 'static
where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    let queued = tracing::info_span!(
        parent: &event_span,
        "email_focus.queue",
        thread_id = Empty,
        link_id = Empty,
        event_age_ms = event_age_ms(published_at_ms),
    );
    match &work {
        FocusWork::Classify(thread_id) => {
            queued.record("thread_id", tracing::field::display(thread_id))
        }
        FocusWork::Recheck(recheck) => {
            queued.record("link_id", tracing::field::display(recheck.link_id))
        }
    };
    async move {
        drop(queued);
        match work {
            FocusWork::Classify(thread_id) => {
                classify(
                    &service,
                    thread_id,
                    owner,
                    &ahead,
                    published_at_ms,
                    &metrics,
                )
                .await;
            }
            // Holds its slot until done, so rechecks stay bounded too.
            FocusWork::Recheck(work) => {
                let _ = rechecks
                    .spawn(async move { recheck(&service, work).await }.in_current_span())
                    .await
                    .inspect_err(
                        |error| tracing::error!(error = ?error, "focus recheck task failed"),
                    );
            }
        }
    }
    .instrument(event_span)
}

/// Consume `macro.email` under the `email-focus` group until `shutdown`, which
/// drops the classifications in flight and waits for the rechecks. Receive and commit failures are logged
/// and skipped, as in the activity consumer: a restart would only re-run the
/// startup sweep. Fails once the consumer has held no partition for
/// [`UNASSIGNED_LIMIT`], so the worker restarts.
pub async fn run_focus_consumer<S, P, C, N, D, E>(
    brokers: &str,
    service: Arc<FocusService<S, P, C, N, D, E>>,
    ahead: AheadDrafts,
    metrics: FocusMetrics,
    shutdown: CancellationToken,
) -> Result<(), Report>
where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    let consumer = KafkaEventConsumer::<EmailFocusGroup>::from_env(brokers)?;
    let consumer =
        KafkaConsumerAdapter::<EmailFocusGroup, ()>::new(consumer).subscribe::<FocusEvent>()?;
    let consumer: FocusConsumer = MacroEventConsumerService::new(consumer);
    tracing::info!(
        topics = ?FocusEvent::topics(),
        group = EmailFocusGroup::GROUP_NAME,
        "email focus consumer listening"
    );
    let mut classifications = Classifications::new(MAX_CONCURRENT_CLASSIFICATIONS);
    let rechecks = TaskTracker::new();
    let mut commits = tokio::time::interval(COMMIT_INTERVAL);
    commits.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut uncommitted = false;
    let unassigned_for = {
        let mut lost_group = pin!(lost_group(|| Ok(consumer.inner().assignment()?.count())));
        loop {
            let message = tokio::select! {
                biased;
                () = shutdown.cancelled() => break None,
                _ = commits.tick(), if uncommitted => {
                    uncommitted = !commit_read(&consumer);
                    continue;
                }
                () = classifications.next_finished() => continue,
                result = consumer.recv(), if classifications.has_room() => match result {
                    Ok(message) => message,
                    Err(error) => {
                        tracing::error!(error = ?error, "kafka receive error");
                        continue;
                    }
                },
                // After receiving, whose poll applies an assignment librdkafka
                // has just handed over, so a rejoin at the limit counts.
                unassigned_for = &mut lost_group => {
                    tracing::error!(
                        unassigned_for_s = unassigned_for.as_secs(),
                        group = EmailFocusGroup::GROUP_NAME,
                        "email focus consumer lost its group; stopping the worker so it restarts"
                    );
                    break Some(unassigned_for);
                }
            };
            uncommitted = true;
            let span = kafka_util::consumer_span(&**message.inner(), EmailFocusGroup::GROUP_NAME);
            let (thread_id, owner, wrote) = match message.decode_payload() {
                Ok(FocusEvent::EmailMacroEvent(event)) => {
                    let event = &event.event().event;
                    (
                        thread_to_classify(event),
                        owner_of_incoming(event),
                        recheck_for(event),
                    )
                }
                Err(_) => {
                    // Decode errors can echo payload text; log only that it happened.
                    tracing::warn!(parent: &span, "undecodable email event skipped");
                    (None, None, None)
                }
            };
            let published_at_ms = message.inner().timestamp().to_millis();
            // Queued on its own, keyed by the sent message, so it never waits
            // in a thread's place where a later event would replace it.
            if let Some(wrote) = wrote {
                classifications.submit(
                    wrote.message_id,
                    classification(
                        Arc::clone(&service),
                        FocusWork::Recheck(wrote),
                        rechecks.clone(),
                        None,
                        ahead.clone(),
                        published_at_ms,
                        metrics.clone(),
                        span.clone(),
                    ),
                );
            }
            if let Some(thread_id) = thread_id {
                classifications.submit(
                    thread_id,
                    classification(
                        Arc::clone(&service),
                        FocusWork::Classify(thread_id),
                        rechecks.clone(),
                        owner,
                        ahead.clone(),
                        published_at_ms,
                        metrics.clone(),
                        span,
                    ),
                );
            }
        }
    };
    if uncommitted {
        commit_read(&consumer);
    }
    classifications.shutdown().await;
    rechecks.close();
    rechecks.wait().await;
    let Some(unassigned_for) = unassigned_for else {
        return Ok(());
    };
    // Closing a client that lost its group waits on its broker threads, which
    // can hang on the fault that cost it the group. The worker is stopping to
    // restart, so close it on a thread the exiting process does not wait for.
    std::thread::spawn(move || drop(consumer));
    Err(rootcause::report!(
        "the email focus consumer held no partition for {} s; stopping so the worker restarts",
        unassigned_for.as_secs()
    ))
}
