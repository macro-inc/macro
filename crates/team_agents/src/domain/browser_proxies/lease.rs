//! The pool's decisions, as plain functions of what the store read: who
//! gets which free proxy, whether a lease is kept, moved or ends, what a
//! check does to a proxy, and what an import does. No I/O and no clock of
//! their own: the store reads a snapshot under the pool's lock, calls these,
//! and writes what they decide.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::models::{BrowserNetworkEventKind, BrowserNetworkEventReason, ProxyStatus};
use super::{BAD_AFTER_FAILURES, LEASE_STALE_AFTER, PAUSED_GRACE};
use crate::domain::browser_network::{FallbackReason, LeaseRenewal, ProxyCountry, RenewLease};

#[cfg(test)]
mod test;

/// One proxy of the pool as the store read it, in the pool's order (oldest
/// first), which breaks ties between equally good free proxies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolProxy {
    /// Its id.
    pub id: Uuid,
    /// Where its exit IP is.
    pub country: ProxyCountry,
    /// Its standing.
    pub status: ProxyStatus,
    /// When the provider stops serving it, if it said.
    pub expires_at: Option<DateTime<Utc>>,
    /// Its generation.
    pub generation: i64,
    /// Who leases it, if anyone.
    pub lease: Option<PoolLease>,
}

/// A lease as the store read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolLease {
    /// The agent holding it.
    pub agent: MacroUserIdStr<'static>,
    /// When its computer last renewed it.
    pub renewed_at: DateTime<Utc>,
}

impl PoolProxy {
    /// Healthy and not past its expiry at `now`.
    pub fn usable(&self, now: DateTime<Utc>) -> bool {
        self.status == ProxyStatus::Healthy && self.expires_at.is_none_or(|expiry| expiry > now)
    }

    /// Usable and leased by nobody.
    pub fn free(&self, now: DateTime<Utc>) -> bool {
        self.lease.is_none() && self.usable(now)
    }

    /// Healthy or bad, but past its expiry at `now`: it lapses (a bad one
    /// too, so a recheck never revives it).
    pub fn lapses(&self, now: DateTime<Utc>) -> bool {
        matches!(self.status, ProxyStatus::Healthy | ProxyStatus::Bad)
            && self.expires_at.is_some_and(|expiry| expiry <= now)
    }
}

/// A free proxy a waiter or a move may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeProxy {
    /// Its id.
    pub id: Uuid,
    /// Where its exit IP is.
    pub country: ProxyCountry,
}

/// The pool's free proxies at `now`, in the pool's order.
pub fn free_proxies(pool: &[PoolProxy], now: DateTime<Utc>) -> Vec<FreeProxy> {
    pool.iter()
        .filter(|proxy| proxy.free(now))
        .map(|proxy| FreeProxy {
            id: proxy.id,
            country: proxy.country,
        })
        .collect()
}

/// Which free proxy to take: one in `country` if any (only there with
/// [`Fallback::SameCountryOnly`]), `last` among those, else the first.
pub fn choose_free(
    free: &[FreeProxy],
    country: ProxyCountry,
    last: Option<Uuid>,
    fallback: Fallback,
) -> Option<FreeProxy> {
    let in_country = |proxy: &&FreeProxy| proxy.country == country;
    let candidates: Vec<&FreeProxy> = match fallback {
        Fallback::SameCountryOnly => free.iter().filter(in_country).collect(),
        Fallback::AnyCountry if free.iter().any(|proxy| proxy.country == country) => {
            free.iter().filter(in_country).collect()
        }
        Fallback::AnyCountry => free.iter().collect(),
    };
    candidates
        .iter()
        .find(|proxy| Some(proxy.id) == last)
        .or_else(|| candidates.first())
        .map(|proxy| **proxy)
}

/// Whether a proxy outside the wanted country will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// Any free proxy, the wanted country's first.
    AnyCountry,
    /// Only one in the wanted country.
    SameCountryOnly,
}

/// The newest event an agent has, as the line reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewestEvent {
    /// What.
    pub kind: BrowserNetworkEventKind,
    /// Why, if it said.
    pub reason: Option<BrowserNetworkEventReason>,
}

/// Why a new lease is a move: the agent's previous one ended for its proxy's
/// sake (bad, lapsed) or for its country, with nothing in between.
pub fn moved_for(newest: Option<NewestEvent>) -> Option<BrowserNetworkEventReason> {
    let NewestEvent {
        kind: BrowserNetworkEventKind::Released,
        reason: Some(reason),
    } = newest?
    else {
        return None;
    };
    match reason {
        BrowserNetworkEventReason::Bad
        | BrowserNetworkEventReason::Lapsed
        | BrowserNetworkEventReason::Country => Some(reason),
        BrowserNetworkEventReason::NoneFree
        | BrowserNetworkEventReason::Unreachable
        | BrowserNetworkEventReason::ProbeFailed
        | BrowserNetworkEventReason::ForwarderExited
        | BrowserNetworkEventReason::Stale
        | BrowserNetworkEventReason::PausedGrace => None,
    }
}

/// What a computer says of its browser, about the lease it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Observation {
    /// It runs directly for its own reason, in the fallback the computer
    /// named `id` when it applied it.
    Fallback {
        /// Why.
        reason: FallbackReason,
        /// The fallback's id, the same on every report while it lasts.
        id: Uuid,
    },
    /// It runs on its lease's residential IP.
    Residential,
}

/// The event a computer's observation writes: a fallback once per fallback
/// id (`recorded`: an event with its id exists), whatever lease the agent
/// holds now, and `resumed` when the agent's newest event is a fallback it
/// has left.
pub fn observation_event(
    newest: Option<NewestEvent>,
    recorded: bool,
    observation: Observation,
) -> Option<NewestEvent> {
    match observation {
        Observation::Fallback { reason, .. } => (!recorded).then_some(NewestEvent {
            kind: BrowserNetworkEventKind::Direct,
            reason: Some(reason.into()),
        }),
        Observation::Residential => fell_back(newest).then_some(NewestEvent {
            kind: BrowserNetworkEventKind::Resumed,
            reason: None,
        }),
    }
}

/// Whether the agent's browser, by its newest event, fell back to running
/// directly for its own reason (its proxy unreachable, its probe failed, its
/// forwarder gone) while it keeps its lease.
pub fn fell_back(newest: Option<NewestEvent>) -> bool {
    newest.is_some_and(|newest| {
        newest.kind == BrowserNetworkEventKind::Direct
            && newest.reason.is_some_and(is_fallback_reason)
    })
}

/// Failed checks in one batch, with none passing, that read as Macro's own
/// path to the pool being down rather than each proxy failing.
pub const SHARED_OUTAGE_FAILURES: usize = 3;

/// Whether a batch of checks failed as a whole: at least
/// [`SHARED_OUTAGE_FAILURES`] failed and none passed. Its failures count
/// against no proxy.
pub fn shared_outage(passed: usize, failed: usize) -> bool {
    passed == 0 && failed >= SHARED_OUTAGE_FAILURES
}

/// Whether `reason` is one a computer falls back for (not Macro's own).
fn is_fallback_reason(reason: BrowserNetworkEventReason) -> bool {
    match reason {
        BrowserNetworkEventReason::Unreachable
        | BrowserNetworkEventReason::ProbeFailed
        | BrowserNetworkEventReason::ForwarderExited => true,
        BrowserNetworkEventReason::NoneFree
        | BrowserNetworkEventReason::Country
        | BrowserNetworkEventReason::Bad
        | BrowserNetworkEventReason::Lapsed
        | BrowserNetworkEventReason::Stale
        | BrowserNetworkEventReason::PausedGrace => false,
    }
}

/// How long ago a lease was last renewed, against its deadlines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseAge {
    /// Renewed within [`LEASE_STALE_AFTER`]: a renewal keeps it.
    Fresh,
    /// Older, but within [`PAUSED_GRACE`]: kept only while its computer is
    /// asleep (or waking).
    Overdue,
    /// Past [`PAUSED_GRACE`]: no renewal keeps it; it ends and the agent
    /// gets in line.
    PastGrace,
}

/// What a renewal does to the lease the agent holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenewalVerdict {
    /// The lease is renewed.
    Keep,
    /// The lease ends for this reason and the agent gets in line (it may
    /// get the same proxy back at once, as a new lease).
    End(BrowserNetworkEventReason),
}

/// Decide a renewal by the lease's age and whether its computer is asleep
/// now: what the stale sweep would decide, so a renewal racing the sweep
/// never keeps what the sweep would end.
pub fn renewal_verdict(age: LeaseAge, pause: ComputerPause) -> RenewalVerdict {
    match (age, pause) {
        (LeaseAge::Fresh, _) | (LeaseAge::Overdue, ComputerPause::Paused) => RenewalVerdict::Keep,
        (LeaseAge::Overdue, ComputerPause::NotPaused) => {
            RenewalVerdict::End(BrowserNetworkEventReason::Stale)
        }
        (LeaseAge::PastGrace, _) => RenewalVerdict::End(BrowserNetworkEventReason::PausedGrace),
    }
}

/// How long a lease may still be used, by its provider's expiry, at `now`:
/// `None` when the provider gave none, zero when it has passed.
pub fn valid_for(
    expires_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<chrono::Duration> {
    expires_at.map(|expiry| (expiry - now).max(chrono::Duration::zero()))
}

/// The age of a lease last renewed at `renewed_at`, at `now`.
pub fn lease_age(renewed_at: DateTime<Utc>, now: DateTime<Utc>) -> LeaseAge {
    if renewed_at >= now - LEASE_STALE_AFTER {
        LeaseAge::Fresh
    } else if renewed_at >= now - PAUSED_GRACE {
        LeaseAge::Overdue
    } else {
        LeaseAge::PastGrace
    }
}

/// An agent in line whose computer is asking, in line order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiter {
    /// The agent.
    pub agent: MacroUserIdStr<'static>,
    /// The country it prefers.
    pub country: ProxyCountry,
    /// The proxy it last held, if any.
    pub last_proxy: Option<Uuid>,
    /// Its newest event.
    pub newest: Option<NewestEvent>,
}

/// A waiter served: it leases `proxy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The agent.
    pub agent: MacroUserIdStr<'static>,
    /// The proxy it leases.
    pub proxy: FreeProxy,
    /// Why it is a move, if it is one.
    pub moved_for: Option<BrowserNetworkEventReason>,
}

/// Serve the line in order, first come first served, until no proxy is
/// free: any free proxy serves any waiter, so the first left without means
/// the rest are too. Returns the assignments and the proxies still free.
pub fn serve_line(
    waiters: impl IntoIterator<Item = Waiter>,
    mut free: Vec<FreeProxy>,
) -> (Vec<Assignment>, Vec<FreeProxy>) {
    let mut assigned = Vec::new();
    for waiter in waiters {
        let Some(proxy) = choose_free(
            &free,
            waiter.country,
            waiter.last_proxy,
            Fallback::AnyCountry,
        ) else {
            break;
        };
        free.retain(|candidate| candidate.id != proxy.id);
        assigned.push(Assignment {
            agent: waiter.agent,
            proxy,
            moved_for: moved_for(waiter.newest),
        });
    }
    (assigned, free)
}

/// What becomes of an agent's lease when its computer asks, after the line
/// was served (so a proxy still free is owed to nobody ahead of it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseDecision {
    /// It keeps the lease it has.
    Keep,
    /// It leases outside its country and one in its country is free: it
    /// moves there.
    Move(FreeProxy),
    /// It has no lease: it waits in line, browsing directly.
    Wait,
}

/// Decide `current` (the agent's lease, by its proxy's country) for an agent
/// preferring `preferred`, given the proxies free after serving the line.
pub fn settle(
    current: Option<ProxyCountry>,
    preferred: ProxyCountry,
    free: &[FreeProxy],
) -> LeaseDecision {
    let Some(country) = current else {
        return LeaseDecision::Wait;
    };
    if country == preferred {
        return LeaseDecision::Keep;
    }
    match choose_free(free, preferred, None, Fallback::SameCountryOnly) {
        Some(proxy) => LeaseDecision::Move(proxy),
        None => LeaseDecision::Keep,
    }
}

/// What a computer's renewal tells it: kept only when it names the lease it
/// holds now, proxy and generation.
pub fn renewal(asked: &RenewLease, lease: Option<(Uuid, i64)>) -> LeaseRenewal {
    match lease {
        Some((proxy_id, generation))
            if asked.proxy_id == Some(proxy_id) && asked.generation == Some(generation) =>
        {
            LeaseRenewal::Kept
        }
        Some(_) => LeaseRenewal::Changed,
        None => LeaseRenewal::None,
    }
}

/// What a check does to a healthy proxy with `failures` in a row so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutcome {
    /// Passed: its failures clear.
    Passed,
    /// A bad proxy passed: it is healthy again at a new generation.
    Revived,
    /// A bad or lapsed proxy stays out (a lapsed one is never revived).
    StillBad,
    /// Failed, not yet bad: `failures` in a row now.
    Failed {
        /// Failures in a row.
        failures: i16,
    },
    /// Failed and goes bad: its lease ends.
    Bad {
        /// Failures in a row.
        failures: i16,
    },
}

/// Whether a check is the last word on its proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckWeight {
    /// A routine check: the [`BAD_AFTER_FAILURES`]th failure in a row makes
    /// the proxy bad.
    Routine,
    /// A check its agent's computer asked for after the proxy failed it: one
    /// failure makes it bad.
    Conclusive,
}

/// Judge a check of a proxy in `status` with `failures` in a row so far. A
/// bad proxy is checked like the rest, so one a shared outage marked bad
/// comes back. A lapsed one is never checked.
pub fn judge_check(
    status: ProxyStatus,
    failures: i16,
    passed: bool,
    weight: CheckWeight,
) -> CheckOutcome {
    match (status, passed) {
        (ProxyStatus::Bad, true) => return CheckOutcome::Revived,
        (ProxyStatus::Bad | ProxyStatus::Lapsed, false) => return CheckOutcome::StillBad,
        (ProxyStatus::Lapsed, true) => return CheckOutcome::StillBad,
        (ProxyStatus::Healthy, true) => return CheckOutcome::Passed,
        (ProxyStatus::Healthy, false) => {}
    }
    let failures = failures.saturating_add(1);
    match weight {
        CheckWeight::Conclusive => CheckOutcome::Bad { failures },
        CheckWeight::Routine if failures >= BAD_AFTER_FAILURES => CheckOutcome::Bad { failures },
        CheckWeight::Routine => CheckOutcome::Failed { failures },
    }
}

/// A lease its computer stopped renewing for [`LEASE_STALE_AFTER`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleLease {
    /// The agent holding it.
    pub agent: MacroUserIdStr<'static>,
    /// The proxy.
    pub proxy_id: Uuid,
    /// The lease's generation.
    pub generation: i64,
    /// When its computer last renewed it.
    pub renewed_at: DateTime<Utc>,
    /// Whether that was longer ago than [`PAUSED_GRACE`] too, so even a
    /// sleeping computer loses it.
    pub past_grace: bool,
}

/// What a round does to the pool at `now`, before checks and serving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundAction {
    /// A healthy proxy past its expiry lapses (its lease ends).
    Lapse(Uuid),
    /// A lease its computer stopped renewing may end (see [`stale_action`]).
    Stale(StaleLease),
}

/// The round's actions on `pool` at `now`: lapses first, then stale leases
/// on proxies that don't lapse, oldest renewal first.
pub fn round(pool: &[PoolProxy], now: DateTime<Utc>) -> Vec<RoundAction> {
    let lapses = pool
        .iter()
        .filter(|proxy| proxy.lapses(now))
        .map(|proxy| RoundAction::Lapse(proxy.id));
    let mut stale: Vec<StaleLease> = pool
        .iter()
        .filter(|proxy| !proxy.lapses(now))
        .filter_map(|proxy| {
            let lease = proxy.lease.as_ref()?;
            (lease.renewed_at < now - LEASE_STALE_AFTER).then(|| StaleLease {
                agent: lease.agent.clone(),
                proxy_id: proxy.id,
                generation: proxy.generation,
                renewed_at: lease.renewed_at,
                past_grace: lease.renewed_at < now - PAUSED_GRACE,
            })
        })
        .collect();
    stale.sort_by_key(|lease| lease.renewed_at);
    lapses
        .chain(stale.into_iter().map(RoundAction::Stale))
        .collect()
}

/// Whether an agent's computer is asleep or stopped (so its lease has the
/// grace window).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputerPause {
    /// Asleep, stopped or waking.
    Paused,
    /// Running, or there is no computer.
    NotPaused,
}

/// What becomes of a stale lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleAction {
    /// Kept: its computer sleeps within the grace window.
    Keep,
    /// Ended, for this reason.
    Release(BrowserNetworkEventReason),
}

/// Decide a stale lease.
pub fn stale_action(lease: &StaleLease, pause: ComputerPause) -> StaleAction {
    match (pause, lease.past_grace) {
        (ComputerPause::Paused, false) => StaleAction::Keep,
        (ComputerPause::Paused, true) => {
            StaleAction::Release(BrowserNetworkEventReason::PausedGrace)
        }
        (ComputerPause::NotPaused, _) => StaleAction::Release(BrowserNetworkEventReason::Stale),
    }
}

/// How a listed proxy compares with the one already at its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// None is there.
    New,
    /// One is, with the same sign-in, scheme, country and expiry, in this
    /// standing.
    Same(ProxyStatus),
    /// One is, and something differs.
    Changed,
}

/// What an import does with one listed proxy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportAction {
    /// Add it.
    Add,
    /// Nothing: it is already there as listed.
    Unchanged,
    /// Make the bad proxy healthy again: listing it again as it is means
    /// the operator vouches for it.
    Revive,
    /// Replace its sign-in, scheme, country and expiry, healthy again.
    Replace,
}

/// Decide one listed proxy.
pub fn import_action(listed: Listed) -> ImportAction {
    match listed {
        Listed::New => ImportAction::Add,
        Listed::Same(ProxyStatus::Bad) => ImportAction::Revive,
        Listed::Same(ProxyStatus::Healthy | ProxyStatus::Lapsed) => ImportAction::Unchanged,
        Listed::Changed => ImportAction::Replace,
    }
}
