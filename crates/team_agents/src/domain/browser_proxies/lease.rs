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

    /// Healthy, but past its expiry at `now`: it lapses.
    pub fn lapses(&self, now: DateTime<Utc>) -> bool {
        self.status == ProxyStatus::Healthy && self.expires_at.is_some_and(|expiry| expiry <= now)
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

/// Whether a computer's fallback to direct is news: once per fallback, so
/// not when the agent's newest event already says it, for the same reason.
pub fn fallback_is_news(newest: Option<NewestEvent>, reason: FallbackReason) -> bool {
    newest
        != Some(NewestEvent {
            kind: BrowserNetworkEventKind::Direct,
            reason: Some(reason.into()),
        })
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

/// Judge a check.
pub fn judge_check(failures: i16, passed: bool, weight: CheckWeight) -> CheckOutcome {
    if passed {
        return CheckOutcome::Passed;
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
