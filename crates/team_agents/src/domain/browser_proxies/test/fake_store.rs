//! The pool in memory, with the store's documented rules: every call is one
//! step under the mutex, as the Postgres store's are under the pool lock,
//! and `clock` is the database's clock.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::super::lease::{
    self, Assignment, CheckOutcome, CheckWeight, ComputerPause, LeaseDecision, NewestEvent,
    Observation, PoolLease, PoolProxy, RenewalVerdict, RoundAction, StaleLease, Waiter,
};
use super::super::*;
use crate::domain::browser_network::{Host, ProxyCountry};

#[derive(Debug, Clone)]
pub(super) struct ProxyRow {
    pub(super) proxy: StoredProxy,
    pub(super) status: ProxyStatus,
    pub(super) failures: i16,
    pub(super) generation: i64,
    pub(super) last_checked: Option<DateTime<Utc>>,
    pub(super) lease: Option<(MacroUserIdStr<'static>, DateTime<Utc>)>,
}

#[derive(Default)]
pub(super) struct PoolState {
    pub(super) clock: DateTime<Utc>,
    pub(super) proxies: Vec<ProxyRow>,
    /// Agent and when it got in line, in no particular order.
    pub(super) waiting: Vec<(MacroUserIdStr<'static>, DateTime<Utc>)>,
    pub(super) asked: Vec<(MacroUserIdStr<'static>, DateTime<Utc>)>,
    pub(super) last: Vec<(MacroUserIdStr<'static>, Uuid)>,
    pub(super) countries: Vec<(MacroUserIdStr<'static>, ProxyCountry)>,
    pub(super) events: Vec<(MacroUserIdStr<'static>, BrowserNetworkEvent)>,
    /// Fallback ids recorded, by agent.
    pub(super) fallback_ids: Vec<(MacroUserIdStr<'static>, Uuid)>,
    /// Browser network key hashes, with the computer each was issued to.
    pub(super) keys: Vec<(
        crate::domain::browser_network::key::BrowserNetworkKeyHash,
        ComputerCaller,
    )>,
}

#[derive(Clone, Default)]
pub(super) struct FakeStore(pub(super) Arc<Mutex<PoolState>>);

#[derive(Debug, thiserror::Error)]
#[error("fake store")]
pub(super) struct FakeError;

impl PoolState {
    fn event(
        &mut self,
        agent: &MacroUserIdStr<'static>,
        kind: BrowserNetworkEventKind,
        reason: Option<BrowserNetworkEventReason>,
        country: Option<ProxyCountry>,
    ) {
        let at = self.clock;
        self.events.push((
            agent.clone(),
            BrowserNetworkEvent {
                id: Uuid::now_v7(),
                at,
                kind,
                reason,
                country,
            },
        ));
    }

    fn usable(&self, row: &ProxyRow) -> bool {
        row.status == ProxyStatus::Healthy
            && row
                .proxy
                .expires_at
                .is_none_or(|expiry| expiry > self.clock)
    }

    fn leases(&self, agent: &MacroUserIdStr<'_>) -> Option<usize> {
        self.proxies.iter().position(|row| {
            row.lease
                .as_ref()
                .is_some_and(|(holder, _)| holder.as_ref() == agent.as_ref())
        })
    }

    fn country_of(&self, agent: &MacroUserIdStr<'_>) -> ProxyCountry {
        self.countries
            .iter()
            .find(|(holder, _)| holder.as_ref() == agent.as_ref())
            .map(|(_, country)| *country)
            .unwrap_or_default()
    }

    fn release(
        &mut self,
        agent: &MacroUserIdStr<'static>,
        proxy_id: Uuid,
        reason: BrowserNetworkEventReason,
    ) {
        self.last.retain(|(holder, _)| holder != agent);
        self.last.push((agent.clone(), proxy_id));
        self.event(agent, BrowserNetworkEventKind::Released, Some(reason), None);
    }

    fn get_in_line(&mut self, agent: &MacroUserIdStr<'static>) -> bool {
        let waiting = self.waiting.iter().any(|(waiter, _)| waiter == agent);
        if waiting || self.leases(agent).is_some() {
            return false;
        }
        let since = self.clock;
        self.waiting.push((agent.clone(), since));
        true
    }

    fn take(
        &mut self,
        agent: &MacroUserIdStr<'static>,
        index: usize,
        moved_for: Option<BrowserNetworkEventReason>,
    ) {
        let now = self.clock;
        let row = &mut self.proxies[index];
        row.lease = Some((agent.clone(), now));
        row.generation += 1;
        let proxy = row.proxy.clone();
        self.waiting.retain(|(waiter, _)| waiter != agent);
        self.last.retain(|(holder, _)| holder != agent);
        self.last.push((agent.clone(), proxy.id));
        let kind = if moved_for.is_some() {
            BrowserNetworkEventKind::Moved
        } else {
            BrowserNetworkEventKind::Leased
        };
        self.event(agent, kind, moved_for, Some(proxy.country));
    }

    /// The pool as the store's decisions read it.
    fn pool(&self) -> Vec<PoolProxy> {
        self.proxies
            .iter()
            .map(|row| PoolProxy {
                id: row.proxy.id,
                country: row.proxy.country,
                status: row.status,
                expires_at: row.proxy.expires_at,
                generation: row.generation,
                lease: row
                    .lease
                    .clone()
                    .map(|(agent, renewed_at)| PoolLease { agent, renewed_at }),
            })
            .collect()
    }

    fn index_of(&self, proxy_id: Uuid) -> usize {
        self.proxies
            .iter()
            .position(|row| row.proxy.id == proxy_id)
            .unwrap()
    }

    fn serve_line(&mut self) -> Vec<Assignment> {
        let cutoff = self.clock - LEASE_STALE_AFTER;
        let mut line: Vec<_> = self
            .waiting
            .iter()
            .filter(|(waiter, _)| {
                self.asked
                    .iter()
                    .any(|(asker, at)| asker == waiter && *at > cutoff)
            })
            .cloned()
            .collect();
        line.sort_by_key(|(_, since)| *since);
        let waiters: Vec<Waiter> = line
            .into_iter()
            .map(|(agent, _)| Waiter {
                country: self.country_of(&agent),
                last_proxy: self
                    .last
                    .iter()
                    .find(|(holder, _)| holder == &agent)
                    .map(|(_, id)| *id),
                newest: self
                    .events
                    .iter()
                    .rev()
                    .find(|(holder, _)| holder == &agent)
                    .map(|(_, event)| NewestEvent {
                        kind: event.kind,
                        reason: event.reason,
                    }),
                agent,
            })
            .collect();

        let (assigned, _) =
            lease::serve_line(waiters, lease::free_proxies(&self.pool(), self.clock));
        for assignment in &assigned {
            let index = self.index_of(assignment.proxy.id);
            self.take(&assignment.agent, index, assignment.moved_for);
        }
        assigned
    }

    /// Tell agents who got in line and still wait that they browse directly.
    fn announce(&mut self, entered: Vec<MacroUserIdStr<'static>>) {
        if !entered.is_empty() {
            self.serve_line();
        }
        for agent in entered {
            if self.waiting.iter().any(|(waiter, _)| waiter == &agent) {
                self.event(
                    &agent,
                    BrowserNetworkEventKind::Direct,
                    Some(BrowserNetworkEventReason::NoneFree),
                    None,
                );
            }
        }
    }

    fn lapse_due(&mut self) -> (u32, Vec<MacroUserIdStr<'static>>) {
        let due: Vec<Uuid> = lease::round(&self.pool(), self.clock)
            .into_iter()
            .filter_map(|action| match action {
                RoundAction::Lapse(proxy_id) => Some(proxy_id),
                RoundAction::Stale(_) => None,
            })
            .collect();
        let mut entered = Vec::new();
        for proxy_id in &due {
            let index = self.index_of(*proxy_id);
            self.proxies[index].status = ProxyStatus::Lapsed;
            if let Some((agent, _)) = self.proxies[index].lease.take() {
                self.release(&agent, *proxy_id, BrowserNetworkEventReason::Lapsed);
                if self.get_in_line(&agent) {
                    entered.push(agent);
                }
            }
        }
        (u32::try_from(due.len()).unwrap(), entered)
    }

    fn current(&self, index: usize) -> ProxyAtGeneration {
        ProxyAtGeneration {
            proxy: self.proxies[index].proxy.clone(),
            generation: self.proxies[index].generation,
        }
    }
}

impl BrowserProxyStore for FakeStore {
    type Err = FakeError;

    async fn computer_for_key(
        &self,
        key_hash: crate::domain::browser_network::key::BrowserNetworkKeyHash,
    ) -> Result<Option<ComputerCaller>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .keys
            .iter()
            .find(|(hash, _)| *hash == key_hash)
            .map(|(_, caller)| caller.clone()))
    }

    async fn renew_kept(&self, _: &MacroUserIdStr<'_>) -> Result<Option<HeldLease>, FakeError> {
        // The fake always takes the locked path; the Postgres store's
        // lockless renewal is tested against Postgres.
        Ok(None)
    }

    async fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
        pause: ComputerPause,
    ) -> Result<Option<HeldLease>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let agent = agent.clone().into_owned();
        let (_, mut entered) = state.lapse_due();
        let now = state.clock;
        state.asked.retain(|(asker, _)| asker != &agent);
        state.asked.push((agent.clone(), now));

        match state.leases(&agent) {
            None => {
                if state.get_in_line(&agent) {
                    entered.push(agent.clone());
                }
            }
            Some(index) => {
                let renewed_at = state.proxies[index].lease.as_ref().map(|(_, at)| *at);
                let verdict =
                    renewed_at.map(|at| lease::renewal_verdict(lease::lease_age(at, now), pause));
                if let Some(RenewalVerdict::End(reason)) = verdict {
                    let proxy_id = state.proxies[index].proxy.id;
                    state.proxies[index].lease = None;
                    state.release(&agent, proxy_id, reason);
                    if state.get_in_line(&agent) {
                        entered.push(agent.clone());
                    }
                }
            }
        }
        state.serve_line();

        let preferred = state.country_of(&agent);
        let current = state.leases(&agent);
        let free = lease::free_proxies(&state.pool(), now);
        let decision = lease::settle(
            current.map(|index| state.proxies[index].proxy.country),
            preferred,
            &free,
        );
        if let (LeaseDecision::Move(replacement), Some(index)) = (decision, current) {
            let old = state.proxies[index].proxy.id;
            state.proxies[index].lease = None;
            state.release(&agent, old, BrowserNetworkEventReason::Country);
            let replacement = state.index_of(replacement.id);
            state.take(
                &agent,
                replacement,
                Some(BrowserNetworkEventReason::Country),
            );
        }

        state.announce(entered);
        let Some(index) = state.leases(&agent) else {
            return Ok(None);
        };
        state.proxies[index].lease = Some((agent, now));
        let lease = state.current(index);
        Ok(Some(HeldLease {
            valid_for: lease::valid_for(lease.proxy.expires_at, now),
            lease,
        }))
    }

    async fn record_observation(
        &self,
        agent: &MacroUserIdStr<'_>,
        on: Option<(Uuid, i64)>,
        observation: Observation,
    ) -> Result<Option<NewestEvent>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let agent = agent.clone().into_owned();
        // Only about the lease the agent still holds.
        if let Some(on) = on {
            let holds = state.proxies.iter().any(|row| {
                row.lease
                    .as_ref()
                    .is_some_and(|(holder, _)| holder == &agent)
                    && (row.proxy.id, row.generation) == on
            });
            if !holds {
                return Ok(None);
            }
        }
        let fallback_id = match observation {
            Observation::Fallback { id, .. } => Some(id),
            Observation::Residential => None,
        };
        let recorded = fallback_id.is_some_and(|id| {
            state
                .fallback_ids
                .iter()
                .any(|(holder, recorded)| holder == &agent && *recorded == id)
        });
        let newest = state
            .events
            .iter()
            .rev()
            .find(|(holder, _)| holder == &agent)
            .map(|(_, event)| NewestEvent {
                kind: event.kind,
                reason: event.reason,
            });
        let written = lease::observation_event(newest, recorded, observation);
        if let Some(event) = written {
            state.event(&agent, event.kind, event.reason, None);
            if let Some(id) = fallback_id {
                state.fallback_ids.push((agent, id));
            }
        }
        Ok(written)
    }

    async fn apply_import(
        &self,
        writes: &[ImportWrite],
    ) -> Result<Option<Vec<Assignment>>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let before = state.proxies.clone();
        for write in writes {
            let applied = match write {
                ImportWrite::Unchanged {
                    proxy_id,
                    generation,
                    status,
                } => state.proxies.iter().any(|row| {
                    row.proxy.id == *proxy_id
                        && row.generation == *generation
                        && row.status == *status
                }),
                ImportWrite::Add(proxy) => {
                    if state
                        .proxies
                        .iter()
                        .any(|row| row.proxy.host == proxy.host && row.proxy.port == proxy.port)
                    {
                        false
                    } else {
                        state.proxies.push(ProxyRow {
                            proxy: proxy.clone(),
                            status: ProxyStatus::Healthy,
                            failures: 0,
                            generation: 0,
                            last_checked: None,
                            lease: None,
                        });
                        true
                    }
                }
                ImportWrite::Replace { proxy, generation } => {
                    match state
                        .proxies
                        .iter_mut()
                        .find(|row| row.proxy.id == proxy.id && row.generation == *generation)
                    {
                        Some(row) => {
                            row.proxy = proxy.clone();
                            row.status = ProxyStatus::Healthy;
                            row.failures = 0;
                            row.last_checked = None;
                            row.generation += 1;
                            true
                        }
                        None => false,
                    }
                }
                ImportWrite::Revive {
                    proxy_id,
                    generation,
                } => match state.proxies.iter_mut().find(|row| {
                    row.proxy.id == *proxy_id
                        && row.generation == *generation
                        && row.status == ProxyStatus::Bad
                }) {
                    Some(row) => {
                        row.status = ProxyStatus::Healthy;
                        row.failures = 0;
                        row.last_checked = None;
                        row.generation += 1;
                        true
                    }
                    None => false,
                },
            };
            if !applied {
                state.proxies = before;
                return Ok(None);
            }
        }
        let (_, entered) = state.lapse_due();
        let assigned = state.serve_line();
        state.announce(entered);
        Ok(Some(assigned))
    }

    async fn lease_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyAtGeneration>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .leases(agent)
            .filter(|index| state.usable(&state.proxies[*index]))
            .map(|index| state.current(index)))
    }

    async fn assign_waiting(&self) -> Result<Vec<Assignment>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let (_, entered) = state.lapse_due();
        let assigned = state.serve_line();
        state.announce(entered);
        Ok(assigned)
    }

    async fn stale_leases(&self) -> Result<Vec<StaleLease>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(lease::round(&state.pool(), state.clock)
            .into_iter()
            .filter_map(|action| match action {
                RoundAction::Stale(lease) => Some(lease),
                RoundAction::Lapse(_) => None,
            })
            .collect())
    }

    async fn release_stale(
        &self,
        lease: &StaleLease,
        reason: BrowserNetworkEventReason,
    ) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        let Some(row) = state.proxies.iter_mut().find(|row| {
            row.proxy.id == lease.proxy_id
                && row.generation == lease.generation
                && row.lease.as_ref().is_some_and(|(holder, renewed)| {
                    holder == &lease.agent && *renewed == lease.renewed_at
                })
        }) else {
            return Ok(false);
        };
        row.lease = None;
        state.release(&lease.agent, lease.proxy_id, reason);
        Ok(true)
    }

    async fn find(
        &self,
        host: &Host,
        port: std::num::NonZeroU16,
    ) -> Result<Option<ExistingProxy>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .position(|row| &row.proxy.host == host && row.proxy.port == port)
            .map(|index| ExistingProxy {
                current: state.current(index),
                status: state.proxies[index].status,
            }))
    }

    async fn add(&self, proxy: &StoredProxy) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        if state
            .proxies
            .iter()
            .any(|row| row.proxy.host == proxy.host && row.proxy.port == proxy.port)
        {
            return Ok(false);
        }
        state.proxies.push(ProxyRow {
            proxy: proxy.clone(),
            status: ProxyStatus::Healthy,
            failures: 0,
            generation: 0,
            last_checked: None,
            lease: None,
        });
        Ok(true)
    }

    async fn replace(&self, proxy: &StoredProxy, generation: i64) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        let Some(row) = state
            .proxies
            .iter_mut()
            .find(|row| row.proxy.id == proxy.id && row.generation == generation)
        else {
            return Ok(false);
        };
        row.proxy = proxy.clone();
        row.status = ProxyStatus::Healthy;
        row.failures = 0;
        row.last_checked = None;
        row.generation += 1;
        Ok(true)
    }

    async fn revive(&self, proxy_id: Uuid, generation: i64) -> Result<bool, FakeError> {
        let mut state = self.0.lock().unwrap();
        let Some(row) = state.proxies.iter_mut().find(|row| {
            row.proxy.id == proxy_id
                && row.generation == generation
                && row.status == ProxyStatus::Bad
        }) else {
            return Ok(false);
        };
        row.status = ProxyStatus::Healthy;
        row.failures = 0;
        row.last_checked = None;
        row.generation += 1;
        Ok(true)
    }

    async fn claim_due_checks(&self, limit: u16) -> Result<Vec<ProxyAtGeneration>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let now = state.clock;
        let due: Vec<usize> = state
            .proxies
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                matches!(row.status, ProxyStatus::Healthy | ProxyStatus::Bad)
                    && row.proxy.expires_at.is_none_or(|expiry| expiry > now)
            })
            .filter(|(_, row)| row.last_checked.is_none_or(|at| at < now - CHECK_EVERY))
            .map(|(index, _)| index)
            .take(usize::from(limit))
            .collect();
        for index in &due {
            state.proxies[*index].last_checked = Some(now);
        }
        Ok(due.into_iter().map(|index| state.current(index)).collect())
    }

    async fn record_check(
        &self,
        proxy_id: Uuid,
        generation: i64,
        holder: Option<&MacroUserIdStr<'_>>,
        passed: bool,
        weight: CheckWeight,
    ) -> Result<CheckRecorded, FakeError> {
        let mut state = self.0.lock().unwrap();
        let (_, mut entered) = state.lapse_due();
        let Some(index) = state.proxies.iter().position(|row| {
            row.proxy.id == proxy_id
                && row.generation == generation
                && matches!(row.status, ProxyStatus::Healthy | ProxyStatus::Bad)
                && holder.is_none_or(|holder| {
                    row.lease
                        .as_ref()
                        .is_some_and(|(leaser, _)| leaser.as_ref() == holder.as_ref())
                })
        }) else {
            state.announce(entered);
            return Ok(CheckRecorded::Superseded);
        };
        let row = &mut state.proxies[index];
        match lease::judge_check(row.status, row.failures, passed, weight) {
            CheckOutcome::Passed => {
                row.failures = 0;
                return Ok(CheckRecorded::Counted);
            }
            CheckOutcome::StillBad => return Ok(CheckRecorded::Counted),
            CheckOutcome::Revived => {
                row.status = ProxyStatus::Healthy;
                row.failures = 0;
                row.generation += 1;
                state.serve_line();
                state.announce(entered);
                return Ok(CheckRecorded::Revived);
            }
            CheckOutcome::Failed { failures } => {
                row.failures = failures;
                return Ok(CheckRecorded::Counted);
            }
            CheckOutcome::Bad { failures } => row.failures = failures,
        }
        row.status = ProxyStatus::Bad;
        row.generation += 1;
        let released = row.lease.take().map(|(agent, _)| agent);
        if let Some(agent) = &released {
            state.release(agent, proxy_id, BrowserNetworkEventReason::Bad);
            if state.get_in_line(agent) {
                entered.push(agent.clone());
            }
        }
        state.serve_line();
        state.announce(entered);
        Ok(CheckRecorded::MarkedBad { released })
    }

    async fn lapse(&self) -> Result<u32, FakeError> {
        let mut state = self.0.lock().unwrap();
        let (lapsed, entered) = state.lapse_due();
        if !entered.is_empty() {
            state.serve_line();
        }
        state.announce(entered);
        Ok(lapsed)
    }

    async fn counts(&self) -> Result<PoolCounts, FakeError> {
        let state = self.0.lock().unwrap();
        let count = |items: usize| u32::try_from(items).unwrap();
        let cutoff = state.clock - LEASE_STALE_AFTER;
        let usable = state.proxies.iter().filter(|row| state.usable(row));
        Ok(PoolCounts {
            usable: count(usable.clone().count()),
            leased: count(usable.filter(|row| row.lease.is_some()).count()),
            bad: count(
                state
                    .proxies
                    .iter()
                    .filter(|row| row.status == ProxyStatus::Bad)
                    .count(),
            ),
            lapsed: count(
                state
                    .proxies
                    .iter()
                    .filter(|row| row.status == ProxyStatus::Lapsed)
                    .count(),
            ),
            waiting: count(state.waiting.len()),
            waiting_asking: count(
                state
                    .waiting
                    .iter()
                    .filter(|(waiter, _)| {
                        state
                            .asked
                            .iter()
                            .any(|(asker, at)| asker == waiter && *at > cutoff)
                    })
                    .count(),
            ),
        })
    }

    async fn events(
        &self,
        agent: &MacroUserIdStr<'_>,
        before: Option<EventCursor>,
        limit: u16,
    ) -> Result<Vec<BrowserNetworkEvent>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .events
            .iter()
            .rev()
            .filter(|(holder, _)| holder.as_ref() == agent.as_ref())
            .map(|(_, event)| event.clone())
            .filter(|event| {
                before.is_none_or(|cursor| (event.at, event.id) < (cursor.at, cursor.id))
            })
            .take(usize::from(limit))
            .collect())
    }
}
