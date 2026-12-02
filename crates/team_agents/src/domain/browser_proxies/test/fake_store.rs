//! The pool in memory, with the store's documented rules: every call is one
//! step under the mutex, as the Postgres store's are under the pool lock,
//! and `clock` is the database's clock.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::super::*;
use crate::domain::browser_network::ProxyCountry;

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

    fn choose_free(
        &self,
        country: ProxyCountry,
        last: Option<Uuid>,
        only_country: bool,
    ) -> Option<usize> {
        self.proxies
            .iter()
            .enumerate()
            .filter(|(_, row)| row.lease.is_none() && self.usable(row))
            .filter(|(_, row)| !only_country || row.proxy.country == country)
            .max_by_key(|(index, row)| {
                (
                    row.proxy.country == country,
                    Some(row.proxy.id) == last,
                    std::cmp::Reverse(*index),
                )
            })
            .map(|(index, _)| index)
    }

    fn serve_line(&mut self) -> Vec<(MacroUserIdStr<'static>, Uuid)> {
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

        let mut assigned = Vec::new();
        for (agent, _) in line {
            let last = self
                .last
                .iter()
                .find(|(holder, _)| holder == &agent)
                .map(|(_, id)| *id);
            let Some(index) = self.choose_free(self.country_of(&agent), last, false) else {
                break;
            };
            let moved_for = self
                .events
                .iter()
                .rev()
                .find(|(holder, _)| holder == &agent)
                .and_then(|(_, event)| {
                    (event.kind == BrowserNetworkEventKind::Released)
                        .then_some(event.reason)
                        .flatten()
                })
                .filter(|reason| {
                    matches!(
                        reason,
                        BrowserNetworkEventReason::Bad
                            | BrowserNetworkEventReason::Lapsed
                            | BrowserNetworkEventReason::Country
                    )
                });
            self.take(&agent, index, moved_for);
            assigned.push((agent, self.proxies[index].proxy.id));
        }
        assigned
    }

    /// Tell agents who got in line and still wait that they browse directly.
    fn announce(&mut self, entered: Vec<MacroUserIdStr<'static>>) {
        for agent in entered {
            if self.waiting.iter().any(|(waiter, _)| waiter == &agent) {
                self.event(
                    &agent,
                    BrowserNetworkEventKind::Direct,
                    Some(BrowserNetworkEventReason::PoolEmpty),
                    None,
                );
            }
        }
    }

    fn lapse_due(&mut self) -> (u32, Vec<MacroUserIdStr<'static>>) {
        let now = self.clock;
        let mut lapsed = 0;
        let mut released = Vec::new();
        for row in &mut self.proxies {
            if row.status == ProxyStatus::Healthy
                && row.proxy.expires_at.is_some_and(|expiry| expiry <= now)
            {
                row.status = ProxyStatus::Lapsed;
                lapsed += 1;
                if let Some((agent, _)) = row.lease.take() {
                    released.push((agent, row.proxy.id));
                }
            }
        }
        let mut entered = Vec::new();
        for (agent, proxy_id) in released {
            self.release(&agent, proxy_id, BrowserNetworkEventReason::Lapsed);
            if self.get_in_line(&agent) {
                entered.push(agent);
            }
        }
        (lapsed, entered)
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

    async fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyAtGeneration>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let agent = agent.clone().into_owned();
        let (_, mut entered) = state.lapse_due();
        let now = state.clock;
        state.asked.retain(|(asker, _)| asker != &agent);
        state.asked.push((agent.clone(), now));

        let current = state.leases(&agent);
        if current.is_none() && state.get_in_line(&agent) {
            entered.push(agent.clone());
        }
        state.serve_line();

        let preferred = state.country_of(&agent);
        if let Some(index) = current
            && state.proxies[index].proxy.country != preferred
            && let Some(replacement) = state.choose_free(preferred, None, true)
        {
            let old = state.proxies[index].proxy.id;
            state.proxies[index].lease = None;
            state.release(&agent, old, BrowserNetworkEventReason::Country);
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
        Ok(Some(state.current(index)))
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

    async fn assign_waiting(&self) -> Result<Vec<(MacroUserIdStr<'static>, Uuid)>, FakeError> {
        let mut state = self.0.lock().unwrap();
        let (_, entered) = state.lapse_due();
        let assigned = state.serve_line();
        state.announce(entered);
        Ok(assigned)
    }

    async fn stale_leases(&self) -> Result<Vec<StaleLease>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .filter_map(|row| {
                let (agent, renewed_at) = row.lease.clone()?;
                (renewed_at < state.clock - LEASE_STALE_AFTER).then_some(StaleLease {
                    agent,
                    proxy_id: row.proxy.id,
                    generation: row.generation,
                    renewed_at,
                    past_grace: renewed_at < state.clock - PAUSED_GRACE,
                })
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

    async fn find(&self, host: &str, port: u16) -> Result<Option<ExistingProxy>, FakeError> {
        let state = self.0.lock().unwrap();
        Ok(state
            .proxies
            .iter()
            .position(|row| row.proxy.host == host && row.proxy.port == port)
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
            .filter(|(_, row)| state.usable(row))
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
        passed: bool,
        conclusive: bool,
    ) -> Result<CheckRecorded, FakeError> {
        let mut state = self.0.lock().unwrap();
        let (_, mut entered) = state.lapse_due();
        let Some(index) = state.proxies.iter().position(|row| {
            row.proxy.id == proxy_id
                && row.generation == generation
                && row.status == ProxyStatus::Healthy
        }) else {
            state.announce(entered);
            return Ok(CheckRecorded::Superseded);
        };
        let row = &mut state.proxies[index];
        if passed {
            row.failures = 0;
            return Ok(CheckRecorded::Counted);
        }
        row.failures += 1;
        if row.failures < BAD_AFTER_FAILURES && !conclusive {
            return Ok(CheckRecorded::Counted);
        }
        row.status = ProxyStatus::Bad;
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
