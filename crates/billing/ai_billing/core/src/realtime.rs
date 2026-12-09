//! Live AI usage: pushes each subscriber its own position when it moves.
//!
//! Writers announce [`UsageChange`]s after they commit: a counted usage row
//! names its seat, and the billing service names the payer whose credits,
//! settlement, settings or period it changed. Every process serving live
//! usage receives every change ([`UsageChangeSource`]) and wakes only its own
//! subscribers the change can move: a payer's change wakes everyone billed to
//! it, a seat's change wakes that user and, on a shared team account, the
//! others billed to the same payer. A woken subscription recomputes its own
//! [`UsageSnapshot`] and pushes it only when it differs from the last one it
//! saw. A change never carries numbers, so a subscriber can receive nothing
//! but its own position, whoever wrote.
//!
//! The period resets with no write at all, so each subscription also wakes
//! itself when its snapshot's period (or monthly credit limit) ends, offset by
//! up to a minute per user so a month's start doesn't wake everyone at once.
//!
//! Subscribing reads only who pays for the user; the full position is read
//! on the first change, or at a per-user time within [`FIRST_READ_SPREAD`],
//! so a deploy that reconnects every socket does not read every position.

#[cfg(test)]
mod test;

use super::models::{BillingPeriod, PayerScope, Result, SeatUsage, UsageSnapshot};
use super::ports::{BillingService, EntitlementSource, UsageReader};
use chrono::{DateTime, Utc};
use futures::stream::BoxStream;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;
use tracing::Instrument as _;

pub use ai_usage_core::UsageChange;

/// The shortest time between two recomputations of one subscription: a
/// burst of changes (an agent's run of model calls) costs one read per gap.
pub const MIN_RECOMPUTE_GAP: Duration = Duration::from_secs(1);
/// The gap before reading again for a teammate's change alone: it moves only
/// the shared headroom, and every online teammate reads for it.
pub const TEAMMATE_RECOMPUTE_GAP: Duration = Duration::from_secs(5);
/// The widest spread of subscriptions' reads after the listener missed
/// changes, so a reconnect doesn't read every position at once.
const MISSED_SPREAD: Duration = Duration::from_secs(90);
/// How long a usage aggregate read for one subscription serves another
/// seat's read of the same seats, unless one of them changed since.
pub const SHARED_USAGE_TTL: Duration = Duration::from_secs(5);
/// Shared usage aggregates kept before old ones are dropped.
const SHARED_USAGE_CAPACITY: usize = 4096;
/// How long a subscription whose snapshot could not be read waits before it
/// tries again with no change to prompt it.
const SNAPSHOT_RETRY: Duration = Duration::from_secs(30);
/// The widest spread of period-reset wake-ups across users.
const RESET_SPREAD_SECS: u64 = 60;
/// The widest spread of new subscriptions' first full reads.
pub const FIRST_READ_SPREAD: Duration = Duration::from_secs(5 * 60);
/// How long a resolved payer is trusted for routing a seat's change.
const PAYER_TTL: chrono::TimeDelta = chrono::TimeDelta::minutes(1);
/// Resolved payers kept for routing before the cache starts over.
const PAYER_CACHE_CAPACITY: usize = 4096;

/// Announces a committed change. Object-safe so the billing service can hold
/// one without a type parameter.
#[async_trait::async_trait]
pub trait UsageChangePublisher: Send + Sync + 'static {
    /// Announce `change`. Best-effort: a lost announcement only delays live
    /// readers until the next change or reconnect, so it never fails the
    /// write that made it.
    async fn publish(&self, change: UsageChange);
}

/// Announces nothing, for hosts without live readers.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpUsageChangePublisher;

#[async_trait::async_trait]
impl UsageChangePublisher for NoOpUsageChangePublisher {
    async fn publish(&self, _change: UsageChange) {}
}

/// What a change source hands over.
#[derive(Debug)]
pub enum ReceivedUsageChange {
    /// A change, with a span parented on the writer's trace.
    Changed {
        /// Whose position moved.
        change: UsageChange,
        /// `ai_billing.usage_changed`, not yet entered.
        span: tracing::Span,
    },
    /// Changes may have been missed (the source reconnected): every
    /// subscriber must look again.
    Missed,
}

/// Every change announced while this process listens.
pub trait UsageChangeSource: Send + 'static {
    /// The next change. Cancel-safe. An error ends this source; the caller
    /// builds a new one.
    fn recv(
        &mut self,
    ) -> impl Future<Output = std::result::Result<ReceivedUsageChange, Report>> + Send;
}

/// Reads one user's position, as the summary does.
pub trait UsageSnapshotReader: Send + Sync + 'static {
    /// `user`'s current-period position.
    fn snapshot(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<UsageSnapshot>> + Send;
}

impl<B: BillingService> UsageSnapshotReader for B {
    fn snapshot(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<UsageSnapshot>> + Send {
        BillingService::snapshot(self, user)
    }
}

/// One pushed position.
#[derive(Debug)]
pub struct AiUsagePush {
    /// The subscriber's own position.
    pub snapshot: UsageSnapshot,
    /// `ai_billing.usage_publish`, which read it: the trace the client joins.
    pub span: tracing::Span,
}

/// Pushes of one subscriber's own position, from now on.
pub type AiUsageStream = BoxStream<'static, AiUsagePush>;

/// Live AI usage for one authenticated user. Object-safe, so request data
/// can carry it without a schema type parameter.
pub trait AiUsageSubscriptionService: Send + Sync + 'static {
    /// Pushes of `user`'s own position whenever it changes from now on. The
    /// position at subscription is not pushed: the client reads it itself.
    fn subscribe(&self, user: MacroUserIdStr<'static>) -> AiUsageStream;
}

/// One local subscriber, as routing sees it.
struct Subscriber {
    user: MacroUserIdStr<'static>,
    /// Who pays for the user's AI, once its first position was read.
    payer: Option<MacroUserIdStr<'static>>,
    /// Whether teammates' usage moves this user's position.
    shared: bool,
    wake: Arc<Wake>,
}

/// Wakes one subscription, with the span of the change that woke it.
#[derive(Default)]
struct Wake {
    notify: Notify,
    trigger: Mutex<Option<tracing::Span>>,
    /// Whether a woken change was the user's own (or their payer's), not
    /// only a teammate's.
    own: AtomicBool,
    /// When to read again after the listener missed changes.
    resync_at: Mutex<Option<Instant>>,
    /// Tells a waiting subscription its timers changed.
    rearm: Notify,
}

impl Wake {
    fn wake(&self, trigger: &tracing::Span, own: bool) {
        *self.trigger.lock().unwrap_or_else(PoisonError::into_inner) = Some(trigger.clone());
        if own {
            self.own.store(true, Ordering::SeqCst);
        }
        self.notify.notify_one();
    }

    fn take_trigger(&self) -> Option<tracing::Span> {
        self.trigger
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    fn take_own(&self) -> bool {
        self.own.swap(false, Ordering::SeqCst)
    }

    fn resync_by(&self, at: Instant) {
        {
            let mut resync_at = self
                .resync_at
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *resync_at = Some(resync_at.map_or(at, |current| current.min(at)));
        }
        self.rearm.notify_one();
    }

    fn resync_at(&self) -> Option<Instant> {
        *self
            .resync_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a resync is due by `now`, clearing it when it is.
    fn take_due_resync(&self, now: Instant) -> bool {
        let mut resync_at = self
            .resync_at
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if resync_at.is_some_and(|at| at <= now) {
            *resync_at = None;
            return true;
        }
        false
    }
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    subscribers: HashMap<u64, Subscriber>,
}

struct Inner<S, E> {
    snapshots: S,
    entitlements: E,
    registry: Mutex<Registry>,
    /// Whether a source has listened before: a later one follows a stretch
    /// in which nothing was heard.
    listened: AtomicBool,
    /// Drops shared usage aggregates a change made stale.
    shared_reads: Option<SharedUsageInvalidator>,
    payers: Mutex<HashMap<MacroUserIdStr<'static>, (MacroUserIdStr<'static>, DateTime<Utc>)>>,
}

impl<S, E> Inner<S, E> {
    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Routes announced changes to this process's subscribers and computes
/// their pushes. Clones share subscribers.
pub struct AiUsageRealtimeService<S, E> {
    inner: Arc<Inner<S, E>>,
}

impl<S, E> Clone for AiUsageRealtimeService<S, E> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<S, E> AiUsageRealtimeService<S, E>
where
    S: UsageSnapshotReader,
    E: EntitlementSource,
{
    /// Build over the reader each push is computed with (the primary, so a
    /// change is never read back stale) and the entitlements that resolve a
    /// seat's payer.
    pub fn new(snapshots: S, entitlements: E) -> Self {
        Self {
            inner: Arc::new(Inner {
                snapshots,
                entitlements,
                registry: Mutex::default(),
                listened: AtomicBool::new(false),
                shared_reads: None,
                payers: Mutex::default(),
            }),
        }
    }

    /// Build over a reader whose usage aggregates subscriptions share
    /// ([`SharedUsageReads`]): `invalidator` drops each aggregate a change
    /// makes stale, before anyone is woken to read it.
    pub fn with_shared_reads(
        snapshots: S,
        entitlements: E,
        invalidator: SharedUsageInvalidator,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                snapshots,
                entitlements,
                registry: Mutex::default(),
                listened: AtomicBool::new(false),
                shared_reads: Some(invalidator),
                payers: Mutex::default(),
            }),
        }
    }

    /// Receive changes from `source` and wake the subscribers each can move,
    /// until the source fails. Run it supervised, rebuilding the source.
    ///
    /// When an earlier source stopped, whatever was announced before this
    /// one listened is unknown, so every current subscriber looks again.
    pub async fn run<C: UsageChangeSource>(
        &self,
        mut source: C,
    ) -> std::result::Result<(), Report> {
        if self.inner.listened.swap(true, Ordering::SeqCst) {
            self.wake_everyone();
        }
        loop {
            match source.recv().await? {
                ReceivedUsageChange::Changed { change, span } => {
                    self.route(&change, &span).instrument(span.clone()).await;
                }
                ReceivedUsageChange::Missed => self.wake_everyone(),
            }
        }
    }

    /// Changes may have been missed: every subscriber reads again, spread
    /// over [`MISSED_SPREAD`] by user.
    fn wake_everyone(&self) {
        let span = tracing::info_span!(
            parent: None,
            "ai_billing.usage_changed",
            ai_billing.change_scope = "missed",
            ai_billing.woken = tracing::field::Empty,
        );
        if let Some(shared_reads) = &self.inner.shared_reads {
            shared_reads.clear();
        }
        let now = Instant::now();
        let registry = self.inner.registry();
        for subscriber in registry.subscribers.values() {
            subscriber
                .wake
                .resync_by(now + spread(&subscriber.user, MISSED_SPREAD));
        }
        span.record("ai_billing.woken", registry.subscribers.len());
    }

    /// Wake every local subscriber `change` can move. Returns how many.
    async fn route(&self, change: &UsageChange, span: &tracing::Span) -> usize {
        let woken = match change {
            UsageChange::Payer(payer) => self.wake_where(span, |subscriber| {
                (subscriber.user == *payer || subscriber.payer.as_ref() == Some(payer))
                    .then_some(true)
            }),
            UsageChange::Seat(user) => {
                if let Some(shared_reads) = &self.inner.shared_reads {
                    shared_reads.changed(user);
                }
                let payer = self.payer_for_teammates(user).await;
                self.wake_where(span, |subscriber| {
                    if subscriber.user == *user {
                        return Some(true);
                    }
                    (subscriber.shared
                        && payer.is_some()
                        && subscriber.payer.as_ref() == payer.as_ref())
                    .then_some(false)
                })
            }
        };
        span.record("ai_billing.woken", woken);
        woken
    }

    /// The payer of `user`, when some other local subscriber shares a team
    /// account and so may be moved by `user`'s spending. `None` otherwise,
    /// without reading anything.
    async fn payer_for_teammates(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Option<MacroUserIdStr<'static>> {
        {
            let registry = self.inner.registry();
            if !registry
                .subscribers
                .values()
                .any(|subscriber| subscriber.shared && subscriber.user != *user)
            {
                return None;
            }
            if let Some(payer) = registry
                .subscribers
                .values()
                .find(|subscriber| subscriber.user == *user)
                .and_then(|subscriber| subscriber.payer.clone())
            {
                return Some(payer);
            }
        }
        let now = Utc::now();
        if let Some((payer, until)) = self
            .inner
            .payers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(user)
            && now < *until
        {
            return Some(payer.clone());
        }
        match self.inner.entitlements.entitlement(user).await {
            Ok(entitlement) => {
                let mut payers = self
                    .inner
                    .payers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if payers.len() >= PAYER_CACHE_CAPACITY {
                    payers.clear();
                }
                payers.insert(user.clone(), (entitlement.payer.clone(), now + PAYER_TTL));
                Some(entitlement.payer)
            }
            Err(error) => {
                tracing::warn!(error = ?error, "could not resolve the payer of a usage change");
                None
            }
        }
    }

    /// Wake each subscriber `matches` names: `Some(own)`, where `own` says the
    /// change was its own or its payer's rather than only a teammate's.
    fn wake_where(
        &self,
        trigger: &tracing::Span,
        matches: impl Fn(&Subscriber) -> Option<bool>,
    ) -> usize {
        let registry = self.inner.registry();
        registry
            .subscribers
            .values()
            .filter_map(|subscriber| matches(subscriber).map(|own| (subscriber, own)))
            .inspect(|(subscriber, own)| subscriber.wake.wake(trigger, *own))
            .count()
    }

    /// Register `user` and return its subscription. It is removed when
    /// dropped.
    fn register(&self, user: MacroUserIdStr<'static>) -> Subscription<S, E> {
        let wake = Arc::new(Wake::default());
        let id = {
            let mut registry = self.inner.registry();
            let id = registry.next_id;
            registry.next_id += 1;
            registry.subscribers.insert(
                id,
                Subscriber {
                    user: user.clone(),
                    payer: None,
                    shared: false,
                    wake: Arc::clone(&wake),
                },
            );
            id
        };
        Subscription {
            service: self.clone(),
            id,
            reset_offset: reset_offset(&user),
            user,
            wake,
            routed: false,
            last: None,
            reset_at: None,
            last_read: None,
        }
    }
}

impl<S, E> AiUsageSubscriptionService for AiUsageRealtimeService<S, E>
where
    S: UsageSnapshotReader,
    E: EntitlementSource,
{
    fn subscribe(&self, user: MacroUserIdStr<'static>) -> AiUsageStream {
        let subscription = self.register(user);
        Box::pin(futures::stream::unfold(
            subscription,
            |mut subscription| async move {
                let push = subscription.next().await;
                Some((push, subscription))
            },
        ))
    }
}

/// Where in the minute after a reset `user` wakes, so a month's start
/// spreads its reads.
fn reset_offset(user: &MacroUserIdStr<'_>) -> chrono::TimeDelta {
    let secs = 1 + user_hash(user) % RESET_SPREAD_SECS;
    chrono::TimeDelta::seconds(i64::try_from(secs).unwrap_or(1))
}

/// `user`'s place within `width`, so work many users start at once spreads.
fn spread(user: &MacroUserIdStr<'_>, width: Duration) -> Duration {
    let width = u64::try_from(width.as_millis()).unwrap_or(u64::MAX);
    Duration::from_millis(user_hash(user) % width.max(1))
}

fn user_hash(user: &MacroUserIdStr<'_>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    user.as_ref().hash(&mut hasher);
    hasher.finish()
}

/// When `snapshot`'s position next changes by itself: its period, or the
/// month its credit limit counts, ends.
fn next_reset(snapshot: &UsageSnapshot) -> DateTime<Utc> {
    [
        Some(snapshot.period_end),
        snapshot
            .credit_purchase
            .as_ref()
            .map(|purchase| purchase.resets_at),
        snapshot
            .auto_reload
            .monthly_budget
            .as_ref()
            .map(|budget| budget.resets_at),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or(snapshot.period_end)
}

/// The instant `at` falls on, never sooner than `floor` from now.
fn instant_at(at: DateTime<Utc>, floor: Duration) -> Instant {
    let wait = (at - Utc::now()).to_std().unwrap_or_default().max(floor);
    Instant::now() + wait
}

/// Why a subscription looks again.
enum Cause {
    /// A change was routed to it.
    Change(Option<tracing::Span>),
    /// Its period (or credit-limit month) ended, or, before its first read,
    /// it is time to learn when that happens.
    Timer,
    /// The listener missed changes: look again, and push what differs.
    Resync,
}

struct Subscription<S, E> {
    service: AiUsageRealtimeService<S, E>,
    id: u64,
    user: MacroUserIdStr<'static>,
    wake: Arc<Wake>,
    reset_offset: chrono::TimeDelta,
    /// Whether routing knows this user's payer yet.
    routed: bool,
    /// The last position read, pushed or not.
    last: Option<serde_json::Value>,
    /// When to read again with no change: the period's end once a position
    /// was read, a spread first read before that.
    reset_at: Option<Instant>,
    last_read: Option<Instant>,
}

impl<S, E> Drop for Subscription<S, E> {
    fn drop(&mut self) {
        self.service.inner.registry().subscribers.remove(&self.id);
    }
}

impl<S, E> Subscription<S, E>
where
    S: UsageSnapshotReader,
    E: EntitlementSource,
{
    /// The next position that differs from the last one read.
    ///
    /// A new subscription reads only who pays for its user (to be routed
    /// teammates' changes) and reads its full position later, at a time spread
    /// over [`FIRST_READ_SPREAD`] by user, unless a change comes first: a
    /// deploy reconnects every socket at once, and the client reads its own
    /// summary on connecting anyway. A change before the first read is
    /// pushed, having nothing to compare with.
    async fn next(&mut self) -> AiUsagePush {
        loop {
            if !self.routed {
                if self.route_self().await {
                    self.routed = true;
                    self.reset_at = Some(Instant::now() + spread(&self.user, FIRST_READ_SPREAD));
                } else {
                    tokio::time::sleep(SNAPSHOT_RETRY + spread(&self.user, SNAPSHOT_RETRY)).await;
                }
                continue;
            }
            let timer = [self.reset_at, self.wake.resync_at()]
                .into_iter()
                .flatten()
                .min();
            let cause = tokio::select! {
                () = self.wake.notify.notified() => Cause::Change(self.wake.take_trigger()),
                () = sleep_until_some(timer) => {
                    if self.wake.take_due_resync(Instant::now()) {
                        Cause::Resync
                    } else {
                        Cause::Timer
                    }
                }
                // The resync timer moved: wait again with it.
                () = self.wake.rearm.notified() => continue,
            };
            let gap = match &cause {
                Cause::Change(_) if !self.wake.take_own() => TEAMMATE_RECOMPUTE_GAP,
                _ => MIN_RECOMPUTE_GAP,
            };
            if let Some(last_read) = self.last_read {
                tokio::time::sleep_until(last_read + gap).await;
            }
            let previous = self.last.clone();
            let span = match &cause {
                Cause::Change(trigger) => tracing::info_span!(
                    parent: trigger.as_ref().and_then(tracing::Span::id),
                    "ai_billing.usage_publish",
                    ai_billing.cause = "change",
                    ai_billing.pushed = tracing::field::Empty,
                ),
                Cause::Timer => tracing::info_span!(
                    parent: None,
                    "ai_billing.usage_publish",
                    ai_billing.cause = if previous.is_some() { "period_reset" } else { "first_read" },
                    ai_billing.pushed = tracing::field::Empty,
                ),
                Cause::Resync => tracing::info_span!(
                    parent: None,
                    "ai_billing.usage_publish",
                    ai_billing.cause = "missed",
                    ai_billing.pushed = tracing::field::Empty,
                ),
            };
            // A first read on the timer only learns the position; the
            // client read its own when it subscribed.
            let first_read = previous.is_none() && matches!(cause, Cause::Timer);
            match self.read(&span).await {
                Some((snapshot, value)) if !first_read && previous.as_ref() != Some(&value) => {
                    span.record("ai_billing.pushed", true);
                    return AiUsagePush { snapshot, span };
                }
                Some(_) => {
                    span.record("ai_billing.pushed", false);
                }
                None => {}
            }
        }
    }

    /// Learn who pays for this user, for routing. `false` when it could not
    /// be read (logged).
    async fn route_self(&mut self) -> bool {
        let span = tracing::info_span!("ai_billing.usage_subscribe");
        let entitlement = match self
            .service
            .inner
            .entitlements
            .entitlement(&self.user)
            .instrument(span.clone())
            .await
        {
            Ok(entitlement) => entitlement,
            Err(error) => {
                span.in_scope(|| {
                    tracing::warn!(error = ?error, "could not route a live ai usage subscription");
                });
                return false;
            }
        };
        if let Some(subscriber) = self.service.inner.registry().subscribers.get_mut(&self.id) {
            subscriber.shared = entitlement.billed_users.len() > 1
                || !matches!(entitlement.scope, PayerScope::Personal);
            subscriber.payer = Some(entitlement.payer);
        }
        true
    }

    /// Read the position, remember it, and update routing and the reset
    /// timer. `None` when it could not be read (logged).
    async fn read(&mut self, span: &tracing::Span) -> Option<(UsageSnapshot, serde_json::Value)> {
        self.last_read = Some(Instant::now());
        let snapshot = match self
            .service
            .inner
            .snapshots
            .snapshot(&self.user)
            .instrument(span.clone())
            .await
        {
            Ok(snapshot) => snapshot,
            Err(error) => {
                span.in_scope(|| {
                    tracing::warn!(error = ?error, "could not read a live ai usage position");
                });
                self.reset_at =
                    Some(Instant::now() + SNAPSHOT_RETRY + spread(&self.user, SNAPSHOT_RETRY));
                return None;
            }
        };
        let value = match serde_json::to_value(&snapshot) {
            Ok(value) => value,
            Err(error) => {
                span.in_scope(|| {
                    tracing::error!(error = ?error, "could not encode a live ai usage position");
                });
                return None;
            }
        };
        if let Some(subscriber) = self.service.inner.registry().subscribers.get_mut(&self.id) {
            subscriber.payer = Some(snapshot.payer.clone());
            subscriber.shared = snapshot.seats > 1 || snapshot.credits_shared_with_team;
        }
        self.reset_at = Some(instant_at(
            next_reset(&snapshot) + self.reset_offset,
            MIN_RECOMPUTE_GAP,
        ));
        self.last = Some(value.clone());
        Some((snapshot, value))
    }
}

/// Sleeps until `at`, or forever without one.
async fn sleep_until_some(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Usage aggregates shared by the subscriptions that read the same seats
/// close together: every online seat of a team reads all of the team's
/// usage, so one change would otherwise read it once per seat. An aggregate
/// serves for [`SHARED_USAGE_TTL`], and never once any of its seats changed
/// after it was started ([`SharedUsageInvalidator::changed`]).
pub struct SharedUsageReads<U> {
    inner: U,
    state: Arc<Mutex<SharedUsageState>>,
}

/// Drops the shared aggregates a change makes stale.
#[derive(Clone)]
pub struct SharedUsageInvalidator(Arc<Mutex<SharedUsageState>>);

type SeatsKey = (Vec<String>, DateTime<Utc>, DateTime<Utc>);

/// One shared aggregate: read once, by whichever reader gets there first,
/// while the others wait for it.
type SharedRead = Arc<tokio::sync::OnceCell<Vec<SeatUsage>>>;

#[derive(Default)]
struct SharedUsageState {
    /// Aggregates by their seats and period, with when their read started.
    reads: HashMap<SeatsKey, (Instant, SharedRead)>,
    /// When each seat last changed, while that can still matter.
    changed: HashMap<String, Instant>,
}

impl SharedUsageState {
    fn prune(&mut self, now: Instant) {
        let fresh = |at: &Instant| now.saturating_duration_since(*at) < SHARED_USAGE_TTL;
        if self.reads.len() >= SHARED_USAGE_CAPACITY {
            self.reads.retain(|_, (at, _)| fresh(at));
        }
        if self.changed.len() >= SHARED_USAGE_CAPACITY {
            self.changed.retain(|_, at| fresh(at));
        }
    }
}

impl<U> SharedUsageReads<U> {
    /// Share `inner`'s aggregates.
    pub fn new(inner: U) -> Self {
        Self {
            inner,
            state: Arc::default(),
        }
    }

    /// The handle that drops this reader's stale aggregates.
    pub fn invalidator(&self) -> SharedUsageInvalidator {
        SharedUsageInvalidator(Arc::clone(&self.state))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, SharedUsageState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SharedUsageInvalidator {
    /// `seat`'s usage changed: no aggregate read before now serves it again.
    pub fn changed(&self, seat: &MacroUserIdStr<'_>) {
        let now = Instant::now();
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.prune(now);
        state.changed.insert(seat.as_ref().to_owned(), now);
    }

    /// Changes may have been missed: drop every aggregate.
    pub fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .reads
            .clear();
    }
}

impl<U: UsageReader> UsageReader for SharedUsageReads<U> {
    async fn usage_cost_cents_by_user(
        &self,
        users: &[MacroUserIdStr<'static>],
        period: BillingPeriod,
    ) -> Result<Vec<SeatUsage>> {
        let mut seats: Vec<String> = users.iter().map(|user| user.as_ref().to_owned()).collect();
        seats.sort_unstable();
        let key = (seats, period.start, period.end);
        let now = Instant::now();
        let read = {
            let mut state = self.state();
            let current = state.reads.get(&key).filter(|(started, _)| {
                now.saturating_duration_since(*started) < SHARED_USAGE_TTL
                    && key.0.iter().all(|seat| {
                        state
                            .changed
                            .get(seat)
                            .is_none_or(|changed| changed < started)
                    })
            });
            match current {
                Some((_, read)) => Arc::clone(read),
                None => {
                    state.prune(now);
                    let read = SharedRead::default();
                    state.reads.insert(key, (now, Arc::clone(&read)));
                    read
                }
            }
        };
        // Concurrent readers of the same seats wait for one query; a failed
        // one leaves the next reader to try.
        let usage = read
            .get_or_try_init(|| self.inner.usage_cost_cents_by_user(users, period))
            .await?
            .clone();
        Ok(usage)
    }
}
