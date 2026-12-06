//! In-memory fakes of the ports, for domain tests.

use crate::domain::ids::ComputerId;
use crate::domain::ports::HostScope;
use bot_id::BotId;
use harness_id::HarnessId;
use macro_user_id::user_id::MacroUserIdStr;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, TimeZone, Utc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use crate::domain::lifecycle::{
    Context, Effect, EffectWorker, Event, HostId, provision, transition,
};
use crate::domain::models::{
    Computer, ComputerDisplayMetadata, ComputerRecord, Host, HostAllocation, HostRecord,
    HostRegistration, NewReservation, PurchaseKey, Reservation, Reserved, SanitizedReason,
};
use crate::domain::ports::{
    Applied, ComputerRepo, DueTimer, GuestProcess, PendingEffect, ReserveError,
};
use crate::domain::service::Clock;
use crate::domain::spec::ComputerResources;

mod image_catalog;
pub use image_catalog::{FakeImageCatalog, FakeImageFileUrls};
mod image_upgrades;
pub use image_upgrades::StoredUpgrade;
mod moves;
mod overcommit;
mod release_channels;
pub use release_channels::FakeReleaseChannels;
mod runtime_releases;
pub use runtime_releases::FakeReleaseCatalog;
mod runtime_updates;
pub use runtime_updates::StoredRuntimeUpdate;
#[cfg(test)]
mod test;
mod usage;

pub const TEAM: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_00aa);
pub const HOST: HostId = HostId::new(Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0001));

pub fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 4, 12, 0, 0).unwrap()
}

pub struct FixedClock;

/// The image every new computer boots in operator tests.
pub const NEW_IMAGE: &str = "macro-box/2026-11-01";

/// New computers of both roles boot [`NEW_IMAGE`].
pub fn fixed_images() -> Arc<dyn crate::domain::image::NewComputerImages> {
    let image = crate::domain::image::GuestImage::try_new(NEW_IMAGE).unwrap();
    Arc::new(crate::domain::image::GuestImages {
        regular: image.clone(),
        agent: image,
    })
}

/// A clock tests move forward, shared with the service under test.
pub struct MovingClock(Mutex<DateTime<Utc>>);

impl MovingClock {
    /// Starting at [`now`].
    pub fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(now())))
    }

    /// Move the clock forward.
    pub fn advance(&self, by: chrono::Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for Arc<MovingClock> {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        now()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FakeError {
    #[error("fake storage error")]
    Storage,
    /// A pool timeout, as the Postgres adapter reports one.
    #[error("{0}")]
    Unavailable(#[source] crate::domain::ports::StorageUnavailable),
}

impl FakeError {
    pub fn unavailable() -> Self {
        Self::Unavailable(crate::domain::ports::StorageUnavailable(
            "pool timed out".into(),
        ))
    }
}

/// One host with `sold_units` of sold capacity and `awake_units` of awake
/// capacity (`sold_units` when unset, so every computer awake fits).
#[derive(Default)]
pub struct FakeRepo {
    pub calls: AtomicUsize,
    pub sold_units: u32,
    pub awake_units: Option<u32>,
    pub reserve_calls: Mutex<usize>,
    pub reservations: Mutex<HashMap<ComputerId, Reservation>>,
    pub purchase_keys: Mutex<HashMap<PurchaseKey, ComputerId>>,
    pub heartbeats: Mutex<Vec<(HostId, DateTime<Utc>)>>,
    pub timers: Mutex<Vec<DueTimer>>,
    pub fail_next_apply: AtomicBool,
    /// While set, converting a reservation fails as storage would, before
    /// anything is written, so the purchase leaves its reservation.
    pub convert_fails: AtomicBool,
    /// `get` calls so far.
    pub gets: AtomicUsize,
    /// The 1-based `get` calls that fail as if no connection could be had.
    pub unavailable_gets: Mutex<Vec<usize>>,
    pub enrollment_locks: Mutex<HashMap<ComputerId, Arc<tokio::sync::Mutex<()>>>>,
    /// Guest claim secret hashes recorded, by computer and generation.
    pub guest_secrets: Mutex<HashMap<(ComputerId, u32), [u8; 32]>>,
    /// Computers whose guest credentials were revoked.
    pub guest_revocations: Mutex<Vec<ComputerId>>,
    pub effect_run_after: Mutex<HashMap<i64, DateTime<Utc>>>,
    pub computers: Mutex<HashMap<ComputerId, Computer>>,
    pub corrupt_ids: Mutex<Vec<ComputerId>>,
    pub effects: Mutex<Vec<PendingEffect>>,
    pub events: Mutex<Vec<(ComputerId, Event)>>,
    pub agent_counts: Mutex<HashMap<ComputerId, u32>>,
    /// The agent teammate each computer was bought for.
    pub agents: Mutex<HashMap<ComputerId, MacroUserIdStr<'static>>>,
    /// Host rows besides the home host [`HOST`].
    pub other_hosts: Mutex<Vec<HostRecord>>,
    /// Hosts besides [`HOST`] that admit purchases, with nothing on them.
    pub other_admitting: Mutex<Vec<HostId>>,
    /// Registrations of other hosts, by name.
    pub registered: Mutex<Vec<crate::domain::models::HostName>>,
    /// The home host row's `max_concurrent_starts`; one when unset.
    pub home_max_concurrent_starts: Option<u32>,
    /// Hosts' overcommit state, hibernations and wake requests.
    pub overcommit: overcommit::FakeOvercommit,
    /// Usage readings, each computer's in the order recorded.
    pub usage: Mutex<HashMap<ComputerId, Vec<crate::domain::usage::StoredSample>>>,
    /// Moves (`domain::moves`), in the order created.
    pub moves: Mutex<Vec<crate::domain::moves::ComputerMove>>,
    /// Image upgrades.
    pub image_upgrades: Mutex<Vec<StoredUpgrade>>,
    /// Runtime update requests, in the order recorded.
    pub runtime_updates: Mutex<Vec<StoredRuntimeUpdate>>,
    /// While set, runtime update stamps fail as storage would.
    pub fail_runtime_update_stamps: AtomicBool,
    /// Notified after each runtime update progress stamp is written.
    pub runtime_update_stamped: tokio::sync::Notify,
    /// Computers whose runtime release was forgotten, in order: what an
    /// earlier lease of an update left them running is unknown.
    pub runtime_versions_forgotten: Mutex<Vec<ComputerId>>,
    /// What each computer's guest installed before its agent first started.
    pub first_runtimes: Mutex<HashMap<ComputerId, crate::domain::runtime_update::RunningRuntime>>,
}

impl crate::domain::agent::ComputerAgents for FakeRepo {
    type Error = std::convert::Infallible;

    async fn agent_of(
        &self,
        computer: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, Self::Error> {
        Ok(self.agents.lock().unwrap().get(&computer).cloned())
    }

    async fn computer_for_agent(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, Self::Error> {
        let computers = self.computers.lock().unwrap();
        Ok(self
            .agents
            .lock()
            .unwrap()
            .iter()
            .find(|(id, linked)| {
                linked.as_ref() == agent.as_ref()
                    && computers.get(id).is_some_and(|c| c.team_id == team_id)
            })
            .map(|(id, _)| *id))
    }

    async fn has_live_computer(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, Self::Error> {
        Ok(self.computer_for_agent(team_id, agent).await?.is_some())
    }

    async fn live_computer_of_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, Self::Error> {
        let computers = self.computers.lock().unwrap();
        Ok(self
            .agents
            .lock()
            .unwrap()
            .iter()
            .find(|(id, linked)| linked.as_ref() == agent.as_ref() && computers.contains_key(id))
            .map(|(id, _)| *id))
    }
}

impl FakeRepo {
    fn record(&self, computer: Computer) -> ComputerRecord {
        if self.corrupt_ids.lock().unwrap().contains(&computer.id) {
            ComputerRecord::NeedsAttention {
                id: computer.id,
                team_id: computer.team_id,
                host_id: Some(computer.host),
                display: ComputerDisplayMetadata::from(&computer),
                reason: SanitizedReason::new("state must satisfy lifecycle field rules"),
            }
        } else {
            computer.into()
        }
    }

    fn awake_units(&self) -> u32 {
        self.awake_units.unwrap_or(self.sold_units)
    }

    fn live_units(&self) -> u32 {
        let computers: u32 = self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.state.is_live())
            .map(|computer| computer.resources.units())
            .sum();
        let held: u32 = self
            .reservations
            .lock()
            .unwrap()
            .values()
            .map(|reservation| reservation.resources.units())
            .sum();
        computers + held
    }

    fn push_effects(&self, computer: &mut Computer, effects: Vec<Effect>, now: DateTime<Utc>) {
        let mut outbox = self.effects.lock().unwrap();
        for effect in effects {
            if let Effect::Create { generation, .. } = &effect {
                computer.enrollment_generation = *generation;
            }
            let id = outbox.iter().map(|pending| pending.id).max().unwrap_or(0) + 1;
            outbox.push(PendingEffect {
                id,
                computer_id: computer.id,
                effect,
                attempts: 0,
                queued_at: now,
            });
            self.effect_run_after.lock().unwrap().insert(id, now);
        }
    }
}

impl ComputerRepo for FakeRepo {
    type Err = FakeError;
    type EnrollmentGuard = tokio::sync::OwnedMutexGuard<()>;
    async fn lock_enrollment(
        &self,
        computer_id: ComputerId,
    ) -> Result<Self::EnrollmentGuard, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let lock = self
            .enrollment_locks
            .lock()
            .unwrap()
            .entry(computer_id)
            .or_default()
            .clone();
        Ok(lock.lock_owned().await)
    }

    async fn record_guest_secret(
        &self,
        computer_id: ComputerId,
        generation: crate::domain::enrollment::EnrollmentGeneration,
        secret_hash: [u8; 32],
    ) -> Result<(), FakeError> {
        self.guest_secrets
            .lock()
            .unwrap()
            .insert((computer_id, generation.get()), secret_hash);
        Ok(())
    }

    async fn revoke_guest_credentials(&self, computer_id: ComputerId) -> Result<(), FakeError> {
        self.guest_revocations.lock().unwrap().push(computer_id);
        Ok(())
    }

    async fn reserve(
        &self,
        reservation: NewReservation,
        now: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<Reserved, ReserveError<FakeError>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.reserve_calls.lock().unwrap() += 1;
        if let Some(id) = self
            .purchase_keys
            .lock()
            .unwrap()
            .get(&reservation.purchase_key)
        {
            if let Some(computer) = self.computers.lock().unwrap().get(id) {
                return Ok(Reserved::Purchased(Box::new(self.record(computer.clone()))));
            }
            if let Some(pending) = self.reservations.lock().unwrap().get(id) {
                return Ok(Reserved::Pending(pending.clone()));
            }
        }
        let units = reservation.resources.units();
        if units > self.awake_units() || self.live_units() + units > self.sold_units {
            return Err(ReserveError::SoldOut);
        }
        let held = Reservation {
            id: reservation.id,
            team_id: reservation.team_id,
            host: HOST,
            purchase_key: reservation.purchase_key,
            name: reservation.name,
            resources: reservation.resources,
            catalog_entry: reservation.catalog_entry,
            created_by: reservation.created_by,
            provision_traceparent: reservation.provision_traceparent,
            expires_at,
            created_at: now,
            agent: reservation.agent,
        };
        self.purchase_keys
            .lock()
            .unwrap()
            .insert(held.purchase_key.clone(), held.id);
        self.reservations
            .lock()
            .unwrap()
            .insert(held.id, held.clone());
        Ok(Reserved::New(held))
    }

    async fn convert_reservation(
        &self,
        reservation_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<Option<Computer>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.convert_fails.load(Ordering::SeqCst) {
            return Err(FakeError::Storage);
        }
        let Some(reservation) = self.reservations.lock().unwrap().remove(&reservation_id) else {
            return Ok(None);
        };
        let (mut state, effects) = provision(
            crate::domain::setup::SetupTimeline::started(reservation.created_at),
            reservation.provision_traceparent.clone(),
            reservation.agent.is_some(),
            Context {
                host: reservation.host,
                enrollment_generation: Default::default(),
                now,
                host_has_room: true,
            },
        );
        let phase = state.phase.clone();
        if let Some(setup) = state.setup.as_mut() {
            setup.advance(&phase, false, false, now);
        }
        let mut computer = Computer {
            id: reservation.id,
            team_id: reservation.team_id,
            name: reservation.name,
            resources: reservation.resources,
            catalog_entry: reservation.catalog_entry,
            host: reservation.host,
            state,
            harness_id: None,
            created_by: reservation.created_by,
            created_at: reservation.created_at,
            enrolled_at: None,
            hibernated_at: None,
            setup_completed_at: None,
            default_agent_id: None,
            image: None,
            enrollment_generation: Default::default(),
        };
        self.push_effects(&mut computer, effects, now);
        self.computers
            .lock()
            .unwrap()
            .insert(computer.id, computer.clone());
        Ok(Some(computer))
    }

    async fn delete_reservation(&self, reservation_id: ComputerId) -> Result<bool, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .reservations
            .lock()
            .unwrap()
            .remove(&reservation_id)
            .is_some())
    }

    async fn reservation(
        &self,
        reservation_id: ComputerId,
    ) -> Result<Option<Reservation>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .reservations
            .lock()
            .unwrap()
            .get(&reservation_id)
            .cloned())
    }

    async fn team_reservations(&self, team_id: Uuid) -> Result<Vec<Reservation>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut held: Vec<Reservation> = self
            .reservations
            .lock()
            .unwrap()
            .values()
            .filter(|reservation| reservation.team_id == team_id)
            .cloned()
            .collect();
        held.sort_by_key(|reservation| reservation.created_at);
        Ok(held)
    }

    async fn reservations_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<Reservation>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut held: Vec<Reservation> = self
            .reservations
            .lock()
            .unwrap()
            .values()
            .filter(|reservation| reservation.created_at <= created_before)
            .cloned()
            .collect();
        held.sort_by_key(|reservation| reservation.created_at);
        held.truncate(limit as usize);
        Ok(held)
    }

    async fn apply(
        &self,
        computer_id: ComputerId,
        event: Event,
        now: DateTime<Utc>,
    ) -> Result<Option<Applied>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_next_apply.swap(false, Ordering::SeqCst) {
            return Err(FakeError::Storage);
        }
        self.events
            .lock()
            .unwrap()
            .push((computer_id, event.clone()));
        if matches!(event, Event::MacrodConnected | Event::GuestConnected) {
            self.note_upgrade_reconnect(computer_id, now);
        }
        let mut computers = self.computers.lock().unwrap();
        let Some(computer) = computers.get_mut(&computer_id) else {
            return Ok(None);
        };
        let transitioned = transition(
            &computer.state,
            &event,
            Context {
                host: computer.host,
                enrollment_generation: computer.enrollment_generation,
                now,
                host_has_room: true,
            },
        );
        let (mut state, effects) = match transitioned {
            Ok(next) => next,
            Err(rejected) => return Ok(Some(Applied::Rejected(rejected))),
        };
        // Latch setup milestones like the Postgres applier.
        let (phase, connected, waiting) = (
            state.phase.clone(),
            state.daemon_connected,
            state.waiting_for_capacity(),
        );
        let agent = crate::domain::setup::AgentProgress {
            reported_online: matches!(event, Event::AgentOnline),
            delivered: matches!(event, Event::AgentDelivered),
        };
        if let Some(setup) = state.setup.as_mut() {
            setup.advance(&phase, connected, waiting, now);
            setup.advance_agent(agent, now);
        }
        // Like the Postgres applier: nothing changed, timeline included,
        // nothing written.
        if state == computer.state && effects.is_empty() {
            return Ok(Some(Applied::Changed(Box::new(computer.clone()))));
        }
        computer.state = state;
        self.push_effects(computer, effects, now);
        Ok(Some(Applied::Changed(Box::new(computer.clone()))))
    }

    async fn get(&self, computer_id: ComputerId) -> Result<Option<ComputerRecord>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let call = self.gets.fetch_add(1, Ordering::SeqCst) + 1;
        if self.unavailable_gets.lock().unwrap().contains(&call) {
            return Err(FakeError::unavailable());
        }
        Ok(self
            .computers
            .lock()
            .unwrap()
            .get(&computer_id)
            .map(|computer| self.record(computer.clone())))
    }

    async fn list_for_team(&self, team_id: Uuid) -> Result<Vec<ComputerRecord>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut computers: Vec<Computer> = self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.team_id == team_id && computer.state.is_live())
            .cloned()
            .collect();
        computers.sort_by_key(|computer| computer.created_at);
        Ok(computers
            .into_iter()
            .map(|computer| self.record(computer))
            .collect())
    }

    async fn find_by_harness(&self, harness_id: HarnessId) -> Result<Option<Computer>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .computers
            .lock()
            .unwrap()
            .values()
            .find(|computer| computer.harness_id == Some(harness_id))
            .cloned())
    }

    async fn awake_computers(&self) -> Result<Vec<(HarnessId, ComputerId)>, FakeError> {
        Ok(self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.state.is_awake())
            .filter_map(|computer| Some((computer.harness_id?, computer.id)))
            .collect())
    }

    async fn awake_person_computers(&self) -> Result<Vec<(HarnessId, ComputerId)>, FakeError> {
        let agents = self.agents.lock().unwrap();
        Ok(self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.state.is_awake() && !agents.contains_key(&computer.id))
            .filter_map(|computer| Some((computer.harness_id?, computer.id)))
            .collect())
    }

    async fn set_harness(
        &self,
        computer_id: ComputerId,
        harness_id: HarnessId,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(computer) = self.computers.lock().unwrap().get_mut(&computer_id) {
            computer.harness_id = Some(harness_id);
        }
        Ok(())
    }

    async fn mark_enrolled(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(computer) = self.computers.lock().unwrap().get_mut(&computer_id) {
            computer.enrolled_at.get_or_insert(now);
        }
        Ok(())
    }

    async fn agent_counts(
        &self,
        computer_ids: &[ComputerId],
    ) -> Result<HashMap<ComputerId, u32>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let counts = self.agent_counts.lock().unwrap();
        Ok(computer_ids
            .iter()
            .filter_map(|id| counts.get(id).map(|count| (*id, *count)))
            .collect())
    }

    async fn record_image(
        &self,
        computer_id: ComputerId,
        image: &crate::domain::image::GuestImage,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(computer) = self.computers.lock().unwrap().get_mut(&computer_id) {
            if computer.image.as_ref() != Some(image) {
                // What finished before the new image no longer speaks for it.
                for update in self.runtime_updates.lock().unwrap().iter_mut() {
                    if update.computer == computer_id && update.outcome.is_some() {
                        update.before_image = true;
                    }
                }
            }
            computer.image = Some(image.clone());
        }
        Ok(())
    }

    async fn record_first_runtime(
        &self,
        computer_id: ComputerId,
        installed: &crate::domain::runtime_update::RunningRuntime,
    ) -> Result<bool, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut first = self.first_runtimes.lock().unwrap();
        if first.contains_key(&computer_id) {
            return Ok(false);
        }
        first.insert(computer_id, installed.clone());
        Ok(true)
    }

    async fn set_default_agent(
        &self,
        computer_id: ComputerId,
        agent_id: BotId,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(computer) = self.computers.lock().unwrap().get_mut(&computer_id) {
            computer.default_agent_id = Some(agent_id);
        }
        Ok(())
    }

    async fn complete_setup(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<Option<ComputerRecord>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let computer = self
            .computers
            .lock()
            .unwrap()
            .get_mut(&computer_id)
            .map(|computer| {
                computer.setup_completed_at.get_or_insert(now);
                computer.clone()
            });
        Ok(computer.map(|computer| self.record(computer)))
    }

    async fn instances_expected(&self, host: HostId) -> Result<Vec<ComputerRecord>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .computers
            .lock()
            .unwrap()
            .values()
            .filter(|computer| computer.host == host && computer.state.is_live())
            .cloned()
            .map(|computer| self.record(computer))
            .collect())
    }

    async fn lease_effects(
        &self,
        worker: EffectWorker,
        scope: HostScope,
        limit: u32,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
    ) -> Result<Vec<PendingEffect>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let effects = self.effects.lock().unwrap();
        let mut due = self.effect_run_after.lock().unwrap();
        let computers = self.computers.lock().unwrap();
        let in_scope = |computer_id: &ComputerId| {
            computers
                .get(computer_id)
                .is_none_or(|computer| scope.includes(computer.host))
        };
        let selected: Vec<PendingEffect> = effects
            .iter()
            .filter(|pending| pending.effect.worker() == worker)
            .filter(|pending| in_scope(&pending.computer_id))
            .filter(|pending| due.get(&pending.id).is_none_or(|at| *at <= now))
            .filter(|pending| {
                !effects.iter().any(|earlier| {
                    earlier.id < pending.id
                        && earlier.computer_id == pending.computer_id
                        && earlier.effect.worker() == worker
                })
            })
            .take(limit as usize)
            .cloned()
            .collect();
        for pending in &selected {
            due.insert(pending.id, lease_until);
        }
        Ok(selected)
    }

    async fn release_effects(
        &self,
        ids: &[i64],
        lease_until: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let effects = self.effects.lock().unwrap();
        let mut due = self.effect_run_after.lock().unwrap();
        for id in ids {
            if effects
                .iter()
                .any(|pending| pending.id == *id && pending.effect.worker() == EffectWorker::Fleet)
                && due.get(id) == Some(&lease_until)
            {
                due.insert(*id, now);
            }
        }
        Ok(())
    }

    async fn complete_effect(&self, id: i64) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.effect_run_after.lock().unwrap().remove(&id);
        self.effects
            .lock()
            .unwrap()
            .retain(|pending| pending.id != id);
        Ok(())
    }

    async fn finish_effect(
        &self,
        id: i64,
        completion: Option<Event>,
        now: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let computer_id = self
            .effects
            .lock()
            .unwrap()
            .iter()
            .find(|pending| pending.id == id)
            .map(|pending| pending.computer_id);
        if let Some(computer_id) = computer_id
            && let Some(event) = completion
        {
            self.apply(computer_id, event, now).await?;
        }
        self.complete_effect(id).await
    }

    async fn retry_effect(
        &self,
        id: i64,
        _error: String,
        retry_at: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.effect_run_after.lock().unwrap().insert(id, retry_at);
        for pending in self.effects.lock().unwrap().iter_mut() {
            if pending.id == id {
                pending.attempts += 1;
            }
        }
        Ok(())
    }

    async fn due_timers(
        &self,
        scope: HostScope,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<DueTimer>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let computers = self.computers.lock().unwrap();
        Ok(self
            .timers
            .lock()
            .unwrap()
            .iter()
            .filter(|timer| timer.fire_at <= now)
            .filter(|timer| {
                computers
                    .get(&timer.computer_id)
                    .is_none_or(|computer| scope.includes(computer.host))
            })
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn fire_timer(
        &self,
        timer: DueTimer,
        instance_status: Option<crate::domain::ports::InstanceStatus>,
        now: DateTime<Utc>,
    ) -> Result<Option<Computer>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.timers
            .lock()
            .unwrap()
            .retain(|pending| *pending != timer);
        Ok(
            match self
                .apply(timer.computer_id, timer.kind.event(instance_status), now)
                .await?
            {
                Some(Applied::Changed(computer)) => Some(*computer),
                Some(Applied::Rejected(_)) | None => None,
            },
        )
    }

    async fn postpone_daemon_timers(
        &self,
        _host: HostId,
        _deadline: DateTime<Utc>,
    ) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn register_host(&self, registration: HostRegistration) -> Result<Host, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let other = self
            .other_hosts
            .lock()
            .unwrap()
            .iter()
            .find(|host| host.name == registration.name)
            .map(|host| host.id);
        self.registered
            .lock()
            .unwrap()
            .push(registration.name.clone());
        Ok(Host {
            id: other.unwrap_or(HOST),
            awake_capacity_units: self.awake_units(),
            sold_capacity_units: self.sold_units,
            name: registration.name,
        })
    }

    async fn heartbeat_host(&self, host: HostId, now: DateTime<Utc>) -> Result<(), FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.heartbeats.lock().unwrap().push((host, now));
        Ok(())
    }

    async fn hosts(&self) -> Result<Vec<HostRecord>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut hosts = vec![HostRecord {
            id: HOST,
            name: crate::domain::models::HostName::try_new("runtime-dev-1").unwrap(),
            connection: None,
            max_concurrent_starts: self.home_max_concurrent_starts.unwrap_or(1),
        }];
        hosts.extend(self.other_hosts.lock().unwrap().iter().cloned());
        Ok(hosts)
    }

    async fn allocation(&self) -> Result<Vec<HostAllocation>, FakeError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let computers = self.computers.lock().unwrap();
        let reservations = self.reservations.lock().unwrap();
        let held: Vec<ComputerResources> = computers
            .values()
            .filter(|computer| computer.state.is_live())
            .map(|computer| computer.resources)
            .chain(
                reservations
                    .values()
                    .map(|reservation| reservation.resources),
            )
            .collect();
        let mut allocation = vec![HostAllocation {
            host: Host {
                id: HOST,
                name: crate::domain::models::HostName::try_new("fake").unwrap(),
                awake_capacity_units: self.awake_units(),
                sold_capacity_units: self.sold_units,
            },
            sold_units: held.iter().map(|resources| resources.units()).sum(),
            vcpus: held.iter().map(|resources| resources.vcpus.get()).sum(),
            memory_gib: held
                .iter()
                .map(|resources| resources.memory_gib.get())
                .sum(),
            disk_gib: held.iter().map(|resources| resources.disk_gib.get()).sum(),
            pool: self
                .overcommit
                .pools
                .lock()
                .unwrap()
                .get(&HOST)
                .copied()
                .unwrap_or(crate::domain::overcommit::StoragePool::NotMeasured),
            pool_limits: fake_pool_limits(),
        }];
        allocation.extend(
            self.other_admitting
                .lock()
                .unwrap()
                .iter()
                .map(|id| HostAllocation {
                    host: Host {
                        id: *id,
                        name: crate::domain::models::HostName::try_new("other").unwrap(),
                        awake_capacity_units: 0,
                        sold_capacity_units: 0,
                    },
                    sold_units: 0,
                    vcpus: 0,
                    memory_gib: 0,
                    disk_gib: 0,
                    pool: crate::domain::overcommit::StoragePool::NotMeasured,
                    pool_limits: fake_pool_limits(),
                }),
        );
        Ok(allocation)
    }
}

/// The default pool limits a new host row takes: 85 % of the pool, judged
/// on the default 30 s report freshness.
pub fn fake_pool_limits() -> crate::domain::overcommit::PoolLimits {
    crate::domain::overcommit::PoolLimits::new(
        crate::domain::overcommit::Percent::new(85),
        chrono::Duration::seconds(30),
    )
    .unwrap()
}

/// A powered-on computer state in `phase`, for fixtures.
pub fn state(phase: crate::domain::lifecycle::Phase) -> crate::domain::lifecycle::ComputerState {
    crate::domain::lifecycle::ComputerState {
        provision_traceparent: None,
        setup: None,
        phase,
        power: crate::domain::lifecycle::Power::On,
        daemon_connected: false,
        daemon_misses: 0,
        recent_crashes: vec![],
        power_on_requested: false,
        capacity_wait: None,
        retried_by_team: false,
        failure: None,
        awaiting_agent: false,
        first_start_failures: 0,
        agent_handed_over: false,
    }
}

/// The deployment fixtures enroll into.
pub fn deployment() -> crate::domain::enrollment::Deployment {
    crate::domain::enrollment::Deployment {
        environment: crate::domain::enrollment::DeploymentEnvironment::Local,
        agent_harness_url: "http://10.210.0.1:8080".parse().unwrap(),
        document_storage_url: "http://10.210.0.1:8081".parse().unwrap(),
        app_url: "http://10.210.0.1:3000".parse().unwrap(),
        egress_url: "http://10.210.0.1:41027".parse().unwrap(),
        telemetry_url: None,
        runtime_bucket_url: Some("https://fixture.s3.amazonaws.com".parse().unwrap()),
    }
}

/// Resolves [`deployment`] every time.
pub struct FixedDeployment;

impl crate::domain::enrollment::DeploymentSource for FixedDeployment {
    fn deployment(
        &self,
    ) -> Result<
        crate::domain::enrollment::Deployment,
        crate::domain::enrollment::DeploymentUnavailable,
    > {
        Ok(deployment())
    }
}

/// Records every setup notice sent; `fail` refuses every send after
/// recording it.
#[derive(Default)]
pub struct FakeSetupNotices {
    pub sent: Mutex<Vec<crate::domain::ports::SetupNotice>>,
    pub fail: AtomicBool,
}

impl crate::domain::ports::SetupNotices for FakeSetupNotices {
    type Err = FakeError;

    async fn send(&self, notice: crate::domain::ports::SetupNotice) -> Result<(), FakeError> {
        self.sent.lock().unwrap().push(notice);
        if self.fail.load(Ordering::SeqCst) {
            return Err(FakeError::Storage);
        }
        Ok(())
    }
}

/// A guest program for a fake [`crate::domain::ports::Fleet::exec`]: it reads
/// its stdin to the end, then writes the stdout `script` makes of it and exits
/// with `script`'s code.
pub fn scripted_process<Err: Send + 'static>(
    script: impl FnOnce(Vec<u8>) -> (Vec<u8>, i32) + Send + 'static,
) -> GuestProcess<Err> {
    let (stdin, mut program_stdin) = tokio::io::duplex(64 * 1024);
    let (mut program_stdout, stdout) = tokio::io::duplex(64 * 1024);
    let program = tokio::spawn(async move {
        let mut input = Vec::new();
        program_stdin.read_to_end(&mut input).await.unwrap();
        let (output, exit_code) = script(input);
        program_stdout.write_all(&output).await.unwrap();
        exit_code
    });

    GuestProcess {
        stdin: Box::pin(stdin),
        stdout: Box::pin(stdout),
        exit: Box::pin(async move { Ok(program.await.unwrap()) }),
    }
}

/// A fixture enrollment for `computer_id`, carrying an agent when `agent`.
pub fn enrollment(computer_id: ComputerId, agent: bool) -> crate::domain::enrollment::Enrollment {
    crate::domain::enrollment::Enrollment {
        computer_id,
        generation: crate::domain::enrollment::EnrollmentGeneration::new(1),
        pairing_id: crate::domain::ids::PairingId::new_from_uuid(Uuid::from_u128(1)),
        device_secret: crate::domain::enrollment::DeviceSecret::new(
            "fixture-pairing-value".to_owned(),
        ),
        name: crate::domain::models::ComputerName::try_new("Fixture computer").unwrap(),
        deployment: deployment(),
        traceparent: None,
        role: if agent {
            crate::domain::enrollment::ComputerRole::Agent
        } else {
            crate::domain::enrollment::ComputerRole::Person
        },
        guest_secret: None,
    }
}
