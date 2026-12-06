//! [`OvercommitRepo`] over [`FakeRepo`]'s computers: hosts' settings and
//! reports, hibernation marks and wake requests, admitted with the same pure
//! [`overcommit::admit`] the Postgres adapter runs.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use super::{FakeError, FakeRepo};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::overcommit::telemetry::WakeReason;
use crate::domain::overcommit::{
    self, AwakeAllocation, HostOvercommit, MemoryReport, Refusal, StoragePool, WakeAdmission,
};
use crate::domain::ports::{OvercommitRepo, RequestedWake, WakeRequest};

/// Overcommit state the fake keeps beside its computers.
#[derive(Default)]
pub struct FakeOvercommit {
    /// Each host's settings, hardware and latest report.
    pub hosts: Mutex<HashMap<HostId, HostOvercommit>>,
    /// When each hibernated computer was hibernated.
    pub hibernated: Mutex<HashMap<ComputerId, DateTime<Utc>>>,
    /// When each wake was first asked for, and why.
    pub wakes: Mutex<HashMap<ComputerId, (DateTime<Utc>, WakeRequest)>>,
    /// When each host last admitted a wake.
    pub last_admitted: Mutex<HashMap<HostId, DateTime<Utc>>>,
    /// Each host's latest storage pool reading.
    pub pools: Mutex<HashMap<HostId, StoragePool>>,
    /// When each computer's agent next has something scheduled.
    pub next_wakes: Mutex<HashMap<ComputerId, DateTime<Utc>>>,
}

impl FakeRepo {
    /// The host's computers due in `[after, before]`, soonest first.
    fn due_on(&self, host: HostId, after: DateTime<Utc>, before: DateTime<Utc>) -> Vec<ComputerId> {
        let computers = self.computers.lock().unwrap();
        let mut due: Vec<(DateTime<Utc>, ComputerId)> = self
            .overcommit
            .next_wakes
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, at)| {
                **at >= after
                    && **at <= before
                    && computers
                        .get(id)
                        .is_some_and(|computer| computer.host == host)
            })
            .map(|(id, at)| (*at, *id))
            .collect();
        due.sort_by_key(|(at, _)| *at);
        due.into_iter().map(|(_, id)| id).collect()
    }
}

impl FakeRepo {
    /// Whether `computer_id` may wake: like the Postgres adapter's admission.
    fn wake_refusal(&self, computer_id: ComputerId, now: DateTime<Utc>) -> Option<Refusal> {
        let computers = self.computers.lock().unwrap();
        let computer = computers.get(&computer_id)?;
        let hosts = self.overcommit.hosts.lock().unwrap();
        let Some(capacity) = hosts.get(&computer.host).and_then(|host| host.capacity) else {
            return Some(Refusal::UnknownHardware);
        };
        let state = hosts.get(&computer.host)?;
        let report = state.report.map(|report| {
            report.with_pending_starts(state.pending_starts, &capacity.policy.live_memory)
        });
        let hibernated = self.overcommit.hibernated.lock().unwrap();
        let awake = computers
            .values()
            .filter(|other| {
                other.host == computer.host
                    && other.id != computer_id
                    && other.state.is_awake()
                    && !hibernated.contains_key(&other.id)
            })
            .fold(AwakeAllocation::default(), |held, other| {
                held.with(other.resources)
            });
        overcommit::admit(&capacity, awake, computer.resources, report, now).err()
    }
}

impl OvercommitRepo for FakeRepo {
    type Err = FakeError;

    async fn host_overcommit(&self, host: HostId) -> Result<Option<HostOvercommit>, FakeError> {
        Ok(self.overcommit.hosts.lock().unwrap().get(&host).cloned())
    }

    async fn held_disk_gib(&self) -> Result<Vec<crate::domain::spec::DiskGib>, FakeError> {
        let mut held: Vec<crate::domain::spec::DiskGib> = self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.state.is_live())
            .map(|computer| computer.resources.disk_gib)
            .chain(
                self.reservations
                    .lock()
                    .unwrap()
                    .values()
                    .map(|reservation| reservation.resources.disk_gib),
            )
            .collect();
        held.sort_unstable_by_key(|disk| disk.get());
        held.dedup();
        Ok(held)
    }

    async fn record_memory_report(
        &self,
        host: HostId,
        report: MemoryReport,
    ) -> Result<(), FakeError> {
        if let Some(state) = self.overcommit.hosts.lock().unwrap().get_mut(&host)
            && state
                .report
                .is_none_or(|old| old.reported_at <= report.reported_at)
        {
            state.report = Some(report);
            // Like the Postgres adapter: only a report measured after the
            // last admitted start clears the pending ones.
            if self
                .overcommit
                .last_admitted
                .lock()
                .unwrap()
                .get(&host)
                .is_none_or(|at| *at <= report.reported_at)
            {
                state.pending_starts = 0;
            }
        }
        Ok(())
    }

    async fn record_pool_report(&self, host: HostId, pool: StoragePool) -> Result<(), FakeError> {
        self.overcommit.pools.lock().unwrap().insert(host, pool);
        Ok(())
    }

    async fn sync_hibernated(
        &self,
        host: HostId,
        hibernated: &[ComputerId],
        at: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        let computers = self.computers.lock().unwrap();
        let mut marks = self.overcommit.hibernated.lock().unwrap();
        let mut wakes = self.overcommit.wakes.lock().unwrap();
        for computer in computers.values().filter(|computer| computer.host == host) {
            if hibernated.contains(&computer.id) {
                marks.entry(computer.id).or_insert(at);
            } else {
                marks.remove(&computer.id);
                wakes.remove(&computer.id);
            }
        }
        Ok(())
    }

    async fn mark_hibernated(
        &self,
        computer_id: ComputerId,
        at: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.overcommit
            .hibernated
            .lock()
            .unwrap()
            .entry(computer_id)
            .or_insert(at);
        Ok(())
    }

    async fn request_wake(
        &self,
        computer_id: ComputerId,
        request: &WakeRequest,
        now: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        if !self
            .overcommit
            .hibernated
            .lock()
            .unwrap()
            .contains_key(&computer_id)
        {
            return Ok(false);
        }
        self.overcommit
            .wakes
            .lock()
            .unwrap()
            .entry(computer_id)
            .or_insert_with(|| (now, request.clone()));
        Ok(true)
    }

    async fn wakes_requested(&self, host: HostId) -> Result<Vec<RequestedWake>, FakeError> {
        let computers = self.computers.lock().unwrap();
        let hibernated = self.overcommit.hibernated.lock().unwrap();
        let mut wakes: Vec<(DateTime<Utc>, RequestedWake)> = self
            .overcommit
            .wakes
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| {
                hibernated.contains_key(id)
                    && computers
                        .get(id)
                        .is_some_and(|computer| computer.host == host)
            })
            .map(|(id, (at, request))| {
                (
                    *at,
                    RequestedWake {
                        computer_id: *id,
                        cause: Some(request.cause),
                        traceparent: request.traceparent.clone(),
                    },
                )
            })
            .collect();
        wakes.sort_by_key(|(at, _)| *at);
        Ok(wakes.into_iter().map(|(_, wake)| wake).collect())
    }

    async fn set_next_wake(
        &self,
        computer_id: ComputerId,
        at: Option<DateTime<Utc>>,
    ) -> Result<(), FakeError> {
        let mut next_wakes = self.overcommit.next_wakes.lock().unwrap();
        match at {
            Some(at) => next_wakes.insert(computer_id, at),
            None => next_wakes.remove(&computer_id),
        };
        Ok(())
    }

    async fn due_by(
        &self,
        host: HostId,
        after: DateTime<Utc>,
        before: DateTime<Utc>,
    ) -> Result<std::collections::HashSet<ComputerId>, FakeError> {
        Ok(self.due_on(host, after, before).into_iter().collect())
    }

    async fn request_due_wakes(
        &self,
        host: HostId,
        after: DateTime<Utc>,
        before: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<std::collections::HashSet<ComputerId>, FakeError> {
        let mut requested = std::collections::HashSet::new();
        for computer_id in self.due_on(host, after, before) {
            let request = WakeRequest {
                cause: WakeReason::Schedule,
                traceparent: None,
            };
            if self.request_wake(computer_id, &request, now).await? {
                requested.insert(computer_id);
            }
        }
        Ok(requested)
    }

    async fn admit_wake(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<WakeAdmission, FakeError> {
        if !self
            .overcommit
            .hibernated
            .lock()
            .unwrap()
            .contains_key(&computer_id)
        {
            return Ok(WakeAdmission::NotHibernated);
        }
        if let Some(refusal) = self.wake_refusal(computer_id, now) {
            return Ok(WakeAdmission::Refused(refusal));
        }
        self.overcommit
            .hibernated
            .lock()
            .unwrap()
            .remove(&computer_id);
        self.overcommit.wakes.lock().unwrap().remove(&computer_id);
        if let Some(host) = self
            .computers
            .lock()
            .unwrap()
            .get(&computer_id)
            .map(|computer| computer.host)
            && let Some(state) = self.overcommit.hosts.lock().unwrap().get_mut(&host)
        {
            state.pending_starts += 1;
            self.overcommit
                .last_admitted
                .lock()
                .unwrap()
                .insert(host, now);
        }
        Ok(WakeAdmission::Admitted)
    }
}
