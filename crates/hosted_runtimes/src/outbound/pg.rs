//! Postgres adapter for [`ComputerRepo`].

use crate::domain::ports::HostScope;
use bot_id::BotId;
use harness_id::HarnessId;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::image::GuestImage;
use crate::domain::lifecycle::{
    Billing, BillingPolicy, ComputerState, Context, Effect, EffectWorker, Event, HostId, TimerKind,
    provision, transition,
};
use crate::domain::models::{
    Computer, ComputerRecord, Funding, Host, HostAllocation, HostRegistration, NewReservation,
    Reservation, Reserved, SanitizedReason,
};
use crate::domain::ports::{Applied, ComputerRepo, DueTimer, PendingEffect, ReserveError};
use crate::domain::size::{ComputerResources, ComputerSize};
use crate::domain::telemetry::invite_purchase_phase;

mod agents;
pub use agents::PgComputerAgents;
mod admission;
mod apply;
mod effect_signals;
pub use effect_signals::PgEffectSignals;
mod hosts;
mod image_upgrades;
mod moves;
mod records;
mod release_channels;
pub use release_channels::PgReleaseChannels;
mod reservations;
mod row;
mod runtime_updates;
mod usage;
use row::{ComputerRow, ReservationRow};

#[cfg(test)]
mod test;

/// Long-lived guards may not occupy every connection needed to persist outcomes.
const COMPUTER_GUARD_CONNECTIONS: u32 = 4;
/// Release unused guard connections between passes.
const COMPUTER_GUARD_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Errors from the Postgres adapter.
#[derive(Debug, thiserror::Error)]
pub enum PgComputerError {
    /// A database operation failed.
    #[error(transparent)]
    Sqlx(sqlx::Error),
    /// No connection could be had from the pool in time.
    #[error("{0}")]
    Unavailable(#[source] crate::domain::ports::StorageUnavailable),
    /// Stored computer data violates a domain contract.
    #[error("stored computer data is invalid: {0}")]
    Corrupt(String),
    /// A row violates a field rule; this diagnostic cannot contain stored values.
    #[error("{0}")]
    InvalidRow(#[from] SanitizedReason),
    /// Only fleet and billing effects are stored in the outbox.
    #[error("{0:?} effects are not stored in the outbox")]
    NotAnOutboxWorker(EffectWorker),
    /// The host row's overcommit settings are incoherent.
    #[error("host {name}: {error}")]
    InvalidHostPolicy {
        /// Host name.
        name: crate::domain::models::HostName,
        /// What is wrong.
        error: crate::domain::overcommit::InvalidOvercommitPolicy,
    },
    /// A host row's endpoint is not a URL.
    #[error("host {name} has an invalid endpoint")]
    InvalidHostEndpoint {
        /// Host name.
        name: crate::domain::models::HostName,
        /// Why it does not parse.
        #[source]
        error: url::ParseError,
    },
}

impl From<sqlx::Error> for PgComputerError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::PoolTimedOut => {
                Self::Unavailable(crate::domain::ports::StorageUnavailable(Box::new(error)))
            }
            error => Self::Sqlx(error),
        }
    }
}

impl From<std::num::TryFromIntError> for PgComputerError {
    fn from(error: std::num::TryFromIntError) -> Self {
        Self::Corrupt(error.to_string())
    }
}

impl From<serde_json::Error> for PgComputerError {
    fn from(error: serde_json::Error) -> Self {
        Self::Corrupt(error.to_string())
    }
}

/// A scope's hosts as storage ids; `None` for every host.
fn host_uuids(scope: &HostScope) -> Option<Vec<Uuid>> {
    scope
        .hosts()
        .map(|hosts| hosts.iter().map(|host| host.into_inner()).collect())
}

/// A stored host name; an invalid one is corrupt data.
fn host_name(name: &str) -> Result<crate::domain::models::HostName, PgComputerError> {
    crate::domain::models::HostName::try_new(name)
        .map_err(|error| PgComputerError::Corrupt(error.to_string()))
}

/// The outbox's `computer_effect_worker`: the workers that lease effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "computer_effect_worker", rename_all = "snake_case")]
enum OutboxWorker {
    Fleet,
    Billing,
    Agents,
}

impl TryFrom<EffectWorker> for OutboxWorker {
    type Error = PgComputerError;
    fn try_from(worker: EffectWorker) -> Result<Self, Self::Error> {
        match worker {
            EffectWorker::Fleet => Ok(Self::Fleet),
            EffectWorker::Billing => Ok(Self::Billing),
            EffectWorker::Agents => Ok(Self::Agents),
            EffectWorker::Timers => Err(PgComputerError::NotAnOutboxWorker(worker)),
        }
    }
}

/// Postgres storage for computers, capacity and lifecycle work.
#[derive(Clone)]
pub struct PgComputerRepo {
    pool: PgPool,
    guards: PgPool,
    policy: BillingPolicy,
}

impl PgComputerRepo {
    /// Build a repository with a separate pool for long-lived guards, applying
    /// transitions under the deployment's billing `policy`.
    pub fn new(pool: PgPool, policy: BillingPolicy) -> Self {
        // Guards outlive provider calls; keep their waiters off the
        // pool used to persist the outcome while the guard is held.
        let guards = sqlx::postgres::PgPoolOptions::new()
            .max_connections(
                pool.options()
                    .get_max_connections()
                    .min(COMPUTER_GUARD_CONNECTIONS),
            )
            .idle_timeout(COMPUTER_GUARD_IDLE_TIMEOUT)
            .connect_lazy_with(pool.connect_options().as_ref().clone());
        Self {
            pool,
            guards,
            policy,
        }
    }
}

impl crate::domain::ports::FleetAttachmentSource for PgComputerRepo {
    type Err = PgComputerError;

    #[tracing::instrument(skip(self), err)]
    async fn attachment(
        &self,
        now: DateTime<Utc>,
    ) -> Result<crate::domain::models::FleetAttachment, Self::Err> {
        let cutoff = now - crate::domain::models::HOST_HEARTBEAT_FRESHNESS;
        let present = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM hosted_runtime_host WHERE updated_at > $1) AS "present!""#,
            cutoff,
        ).fetch_one(&self.pool).await?;
        Ok(crate::domain::models::FleetAttachment::from_operator_present(present))
    }
}

fn units(resources: ComputerResources) -> Result<i32, PgComputerError> {
    Ok(i32::try_from(resources.units())?)
}

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

impl ComputerRepo for PgComputerRepo {
    type Err = PgComputerError;
    type EnrollmentGuard = sqlx::Transaction<'static, sqlx::Postgres>;
    type BillingGuard = sqlx::Transaction<'static, sqlx::Postgres>;

    fn policy(&self) -> BillingPolicy {
        self.policy
    }

    #[tracing::instrument(skip(self), err)]
    async fn lock_enrollment(
        &self,
        computer_id: ComputerId,
    ) -> Result<Self::EnrollmentGuard, PgComputerError> {
        let mut guard = self.guards.begin().await?;
        let key = format!("hosted-enrollment:{computer_id}");
        sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
            .execute(&mut *guard)
            .await?;
        Ok(guard)
    }

    #[tracing::instrument(skip(self), err)]
    async fn lock_billing(
        &self,
        computer_id: ComputerId,
    ) -> Result<Self::BillingGuard, PgComputerError> {
        let mut guard = self.guards.begin().await?;
        let key = format!("hosted-billing:{computer_id}");
        sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
            .execute(&mut *guard)
            .await?;
        Ok(guard)
    }

    #[tracing::instrument(skip(self, reservation), fields(computer_id = %reservation.id), err)]
    async fn reserve(
        &self,
        reservation: NewReservation,
        now: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<Reserved, ReserveError<PgComputerError>> {
        self.insert_reservation(reservation, now, expires_at).await
    }

    #[tracing::instrument(skip(self, billing), err)]
    async fn convert_reservation(
        &self,
        reservation_id: ComputerId,
        billing: Billing,
        now: DateTime<Utc>,
    ) -> Result<Option<Computer>, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "SELECT host.id FROM hosted_runtime_host host JOIN computer_reservation reservation ON reservation.host_id = host.id WHERE reservation.id = $1 FOR UPDATE OF host",
            reservation_id.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let row = sqlx::query_as!(
            ReservationRow,
            r#"
            DELETE FROM computer_reservation WHERE id = $1
            RETURNING id, team_id, host_id, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, name,
                      purchase_key, created_by, extra_items, provision_traceparent, expires_at, created_at, agent_user_id
            "#,
            reservation_id.as_uuid(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let reservation = Reservation::try_from(row)?;
        let host_has_room = Self::host_has_room(
            &mut tx,
            reservation.host,
            reservation.id,
            reservation.resources,
            now,
        )
        .await?;
        let (mut state, effects) = provision(
            billing,
            crate::domain::setup::SetupTimeline::started(reservation.created_at),
            reservation.provision_traceparent.clone(),
            reservation.agent.is_some(),
            Context {
                host: reservation.host,
                enrollment_generation: Default::default(),
                now,
                host_has_room,
                policy: self.policy,
            },
        );
        let generation = effects
            .iter()
            .find_map(|effect| match effect {
                Effect::Create { generation, .. } => Some(*generation),
                _ => None,
            })
            .unwrap_or_default();
        let waiting_for_capacity = state.waiting_for_capacity();
        let (phase, payment) = (state.phase.clone(), state.payment_progress());
        let finished_setup = state
            .setup
            .as_mut()
            .map(|setup| setup.advance(&phase, false, waiting_for_capacity, payment, now))
            .unwrap_or_default();
        let (price_id, comp_reason) = match &reservation.funding {
            Funding::Stripe { price_id } => (Some(price_id.as_str()), None),
            Funding::Comped { reason } => (None, Some(reason.as_str())),
        };
        sqlx::query!(
            r#"
            INSERT INTO hosted_runtime
                (id, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry, price_id,
                 comp_reason, purchase_key, host_id, awake, state, enrollment_generation,
                 created_by, created_at, updated_at, agent_user_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
            "#,
            reservation.id.as_uuid(),
            reservation.team_id,
            reservation.name.as_str(),
            reservation.size as ComputerSize,
            i32::try_from(reservation.resources.vcpus.get())?,
            i32::try_from(reservation.resources.memory_gib.get())?,
            i32::try_from(reservation.resources.disk_gib.get())?,
            reservation.catalog_entry.as_str(),
            price_id,
            comp_reason,
            reservation.purchase_key.as_str(),
            reservation.host.into_inner(),
            state.is_awake(),
            serde_json::to_value(&state)?,
            i64::from(generation.get()),
            reservation.created_by.as_ref(),
            reservation.created_at,
            now,
            reservation.agent.as_ref().map(|agent| agent.as_ref()),
        )
        .execute(&mut *tx)
        .await?;
        if effects.iter().any(Effect::starts_guest) {
            Self::count_admitted_start(&mut tx, reservation.host, now).await?;
        }
        Self::store_effects(&mut tx, reservation.id, effects, now).await?;
        let computer = Computer {
            id: reservation.id,
            team_id: reservation.team_id,
            name: reservation.name,
            size: reservation.size,
            resources: reservation.resources,
            catalog_entry: reservation.catalog_entry,
            funding: reservation.funding,
            host: reservation.host,
            state,
            harness_id: None,
            enrollment_generation: generation,
            created_by: reservation.created_by,
            created_at: reservation.created_at,
            enrolled_at: None,
            hibernated_at: None,
            setup_completed_at: None,
            default_agent_id: None,
            image: None,
        };
        invite_purchase_phase(reservation.agent.is_some(), "commit", tx.commit()).await?;
        Self::record_setup(&computer, &computer.state, &finished_setup);
        Ok(Some(computer))
    }

    async fn delete_reservation(
        &self,
        reservation_id: ComputerId,
    ) -> Result<bool, PgComputerError> {
        let deleted = sqlx::query!(
            "DELETE FROM computer_reservation WHERE id = $1",
            reservation_id.as_uuid()
        )
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected() > 0)
    }

    async fn reservation(
        &self,
        reservation_id: ComputerId,
    ) -> Result<Option<Reservation>, PgComputerError> {
        sqlx::query_as!(
            ReservationRow,
            r#"
            SELECT id, team_id, host_id, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, name,
                   purchase_key, created_by, extra_items, provision_traceparent, expires_at, created_at, agent_user_id
            FROM computer_reservation WHERE id = $1
            "#,
            reservation_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|row| Reservation::try_from(row).map_err(PgComputerError::from))
        .transpose()
    }

    async fn team_reservations(&self, team_id: Uuid) -> Result<Vec<Reservation>, PgComputerError> {
        let rows = sqlx::query_as!(
            ReservationRow,
            r#"
            SELECT id, team_id, host_id, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, name,
                   purchase_key, created_by, extra_items, provision_traceparent, expires_at, created_at, agent_user_id
            FROM computer_reservation WHERE team_id = $1 ORDER BY created_at
            "#,
            team_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Self::reservations(rows)
    }

    async fn reservations_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<Reservation>, PgComputerError> {
        let rows = sqlx::query_as!(
            ReservationRow,
            r#"
            SELECT id, team_id, host_id, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, name,
                   purchase_key, created_by, extra_items, provision_traceparent, expires_at, created_at, agent_user_id
            FROM computer_reservation WHERE created_at <= $1 ORDER BY created_at LIMIT $2
            "#,
            created_before,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?;
        Self::reservations(rows)
    }

    #[tracing::instrument(skip(self, event), err)]
    async fn apply(
        &self,
        computer_id: ComputerId,
        event: Event,
        now: DateTime<Utc>,
    ) -> Result<Option<Applied>, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        let applied = Self::apply_locked(&mut tx, computer_id, &event, now, self.policy).await?;
        tx.commit().await?;
        Ok(applied)
    }

    async fn get(
        &self,
        computer_id: ComputerId,
    ) -> Result<Option<ComputerRecord>, PgComputerError> {
        Ok(sqlx::query_as!(
            ComputerRow,
            r#"
            SELECT id, team_id, host_id, name, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, state, harness_id, created_by,
                   created_at, enrolled_at, enrollment_generation, setup_completed_at, default_agent_id, image, hibernated_at
            FROM hosted_runtime
            WHERE id = $1
            "#,
            computer_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?
        .map(Self::decode_row))
    }

    async fn list_for_team(&self, team_id: Uuid) -> Result<Vec<ComputerRecord>, PgComputerError> {
        let rows = sqlx::query_as!(
            ComputerRow,
            r#"
            SELECT id, team_id, host_id, name, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, state, harness_id, created_by,
                   created_at, enrolled_at, enrollment_generation, setup_completed_at, default_agent_id, image, hibernated_at
            FROM hosted_runtime
            WHERE team_id = $1
            ORDER BY created_at
            "#,
            team_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(self
            .fetch_many(rows)
            .await?
            .into_iter()
            .filter(|record| {
                record
                    .healthy()
                    .is_none_or(|computer| computer.state.is_live())
            })
            .collect())
    }

    async fn find_by_harness(
        &self,
        harness_id: HarnessId,
    ) -> Result<Option<Computer>, PgComputerError> {
        sqlx::query_as!(
            ComputerRow,
            r#"
            SELECT id, team_id, host_id, name, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, state, harness_id, created_by,
                   created_at, enrolled_at, enrollment_generation, setup_completed_at, default_agent_id, image, hibernated_at
            FROM hosted_runtime
            WHERE harness_id = $1
            "#,
            harness_id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?
        .map(Computer::try_from)
        .transpose()
        .map_err(PgComputerError::from)
    }

    async fn awake_computers(&self) -> Result<Vec<(HarnessId, ComputerId)>, PgComputerError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, harness_id AS "harness_id!"
            FROM hosted_runtime
            -- A hibernated guest runs no harnessd; asking would only fail.
            WHERE awake AND hibernated_at IS NULL AND harness_id IS NOT NULL
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                (
                    HarnessId::new_from_uuid(row.harness_id),
                    ComputerId::new_from_uuid(row.id),
                )
            })
            .collect())
    }

    async fn set_harness(
        &self,
        computer_id: ComputerId,
        harness_id: HarnessId,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime SET harness_id = $2 WHERE id = $1",
            computer_id.as_uuid(),
            harness_id.as_uuid(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn mark_enrolled(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime SET enrolled_at = COALESCE(enrolled_at, $2) WHERE id = $1",
            computer_id.as_uuid(),
            now,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn agent_counts(
        &self,
        computer_ids: &[ComputerId],
    ) -> Result<HashMap<ComputerId, u32>, PgComputerError> {
        let ids: Vec<Uuid> = computer_ids.iter().map(|id| id.as_uuid()).collect();
        let rows = sqlx::query!(
            r#"
            SELECT h.computer_id AS "computer_id!", count(*) AS "agents!"
            FROM harnesses h
            JOIN agent_configs a ON a.harness_id = h.id
            JOIN bots b ON b.id = a.bot_id
            WHERE h.computer_id = ANY($1)
              AND h.deleted_at IS NULL
              AND b.deleted_at IS NULL
            GROUP BY h.computer_id
            "#,
            &ids,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok((
                    ComputerId::new_from_uuid(row.computer_id),
                    u32::try_from(row.agents)?,
                ))
            })
            .collect()
    }

    async fn channel_image(
        &self,
        computer_id: ComputerId,
    ) -> Result<crate::domain::image::ChannelImage, PgComputerError> {
        // The pinned channel, else the default (one at most, by
        // `release_channel_one_default`); `release_channel` holds a handful
        // of rows.
        let row = sqlx::query!(
            r#"
            SELECT channel.channel AS "channel?", channel.image_version AS "image_version?"
            FROM hosted_runtime computer
            LEFT JOIN release_channel channel
                ON channel.channel = computer.runtime_channel
                OR (computer.runtime_channel IS NULL AND channel.is_default)
            WHERE computer.id = $1
            "#,
            computer_id.as_uuid(),
        )
        .fetch_one(&self.pool)
        .await?;
        let corrupt = || PgComputerError::Corrupt("invalid release channel image".to_owned());
        let Some(channel) = row.channel else {
            return Ok(crate::domain::image::ChannelImage::NoChannel);
        };
        let channel =
            crate::domain::release_channel::ChannelName::try_new(channel).map_err(|_| corrupt())?;
        let version = row
            .image_version
            .map(|version| semver::Version::parse(&version).map_err(|_| corrupt()))
            .transpose()?;
        Ok(crate::domain::image::ChannelImage::of(
            channel,
            version.as_ref(),
        ))
    }

    async fn record_image(
        &self,
        computer_id: ComputerId,
        image: &GuestImage,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime SET image = $2 WHERE id = $1",
            computer_id.as_uuid(),
            image.as_str(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn set_default_agent(
        &self,
        computer_id: ComputerId,
        agent_id: BotId,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime SET default_agent_id = $2 WHERE id = $1",
            computer_id.as_uuid(),
            agent_id.as_uuid(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn complete_setup(
        &self,
        computer_id: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<Option<ComputerRecord>, PgComputerError> {
        let row = sqlx::query_as!(
            ComputerRow,
            r#"
            UPDATE hosted_runtime
            SET setup_completed_at = COALESCE(setup_completed_at, $2)
            WHERE id = $1
            RETURNING id, team_id, host_id, name, size AS "size: ComputerSize", vcpus, memory_gib, disk_gib, catalog_entry, price_id, comp_reason, state, harness_id, created_by,
                      created_at, enrolled_at, enrollment_generation, setup_completed_at, default_agent_id, image, hibernated_at
            "#,
            computer_id.as_uuid(),
            now,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Self::decode_row))
    }

    async fn instances_expected(
        &self,
        host: HostId,
    ) -> Result<Vec<ComputerRecord>, PgComputerError> {
        Ok(self
            .host_records(host)
            .await?
            .into_iter()
            .filter(|record| {
                record
                    .healthy()
                    .is_none_or(|computer| computer.state.is_live())
            })
            .collect())
    }

    async fn lease_effects(
        &self,
        worker: EffectWorker,
        scope: HostScope,
        limit: u32,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
    ) -> Result<Vec<PendingEffect>, PgComputerError> {
        let worker = OutboxWorker::try_from(worker)?;
        let hosts = host_uuids(&scope);
        // Quarantine stops fleet work, but a billing item removal still runs:
        // it only ever stops a charge, and its item is in the effect. Taking
        // back an agent reads only the computer's agent link.
        let healthy_ids = match worker {
            OutboxWorker::Billing | OutboxWorker::Agents => {
                sqlx::query_scalar!(
                    r#"
                    SELECT DISTINCT effect.computer_id AS "computer_id!"
                    FROM hosted_runtime_effect effect
                    LEFT JOIN hosted_runtime computer ON computer.id = effect.computer_id
                    WHERE effect.worker = $1 AND effect.run_after <= $2
                      AND ($3::UUID[] IS NULL OR computer.host_id = ANY($3))
                    "#,
                    worker as OutboxWorker,
                    now,
                    hosts.as_deref(),
                )
                .fetch_all(&self.pool)
                .await?
            }
            OutboxWorker::Fleet => {
                self.healthy_effect_owners(worker, hosts.as_deref(), now)
                    .await?
            }
        };
        // Only each computer's oldest pending effect is due: a computer's
        // effects run in the order its transitions produced them.
        let rows = sqlx::query!(
            r#"
            UPDATE hosted_runtime_effect
            SET run_after = $4
            WHERE id IN (
                SELECT effect.id
                FROM hosted_runtime_effect effect
                WHERE effect.worker = $1 AND effect.computer_id = ANY($5)
                  AND effect.run_after <= $3
                  AND effect.id = (
                      SELECT MIN(earlier.id) FROM hosted_runtime_effect earlier
                      WHERE earlier.computer_id = effect.computer_id
                        AND earlier.worker = effect.worker
                  )
                ORDER BY effect.id
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, computer_id, effect, attempts, created_at
            "#,
            worker as OutboxWorker,
            i64::from(limit),
            now,
            lease_until,
            &healthy_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                Ok(PendingEffect {
                    id: row.id,
                    computer_id: ComputerId::new_from_uuid(row.computer_id),
                    effect: serde_json::from_value(row.effect)?,
                    attempts: u32::try_from(row.attempts)?,
                    queued_at: row.created_at,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self, ids), fields(count = ids.len() as i64), err)]
    async fn release_effects(
        &self,
        ids: &[i64],
        lease_until: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime_effect SET run_after = $3 WHERE id = ANY($1) AND worker = 'fleet' AND run_after = $2",
            ids,
            lease_until,
            now,
        ).execute(&self.pool).await?;
        Ok(())
    }

    async fn complete_effect(&self, id: i64) -> Result<(), PgComputerError> {
        sqlx::query!("DELETE FROM hosted_runtime_effect WHERE id = $1", id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn finish_effect(
        &self,
        id: i64,
        completion: Option<Event>,
        now: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query!(
            "DELETE FROM hosted_runtime_effect WHERE id = $1 AND worker = 'fleet' RETURNING computer_id",
            id,
        ).fetch_optional(&mut *tx).await?;
        if let Some(deleted) = deleted
            && let Some(event) = completion
        {
            Self::apply_locked(
                &mut tx,
                ComputerId::new_from_uuid(deleted.computer_id),
                &event,
                now,
                self.policy,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn defer_effect(&self, id: i64, run_after: DateTime<Utc>) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime_effect SET run_after = $2 WHERE id = $1",
            id,
            run_after,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn retry_effect(
        &self,
        id: i64,
        error: String,
        retry_at: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            r#"
            UPDATE hosted_runtime_effect
            SET attempts = attempts + 1, last_error = $2, run_after = $3
            WHERE id = $1
            "#,
            id,
            error,
            retry_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn due_timers(
        &self,
        scope: HostScope,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<DueTimer>, PgComputerError> {
        let healthy_ids = self
            .healthy_timer_owners(host_uuids(&scope).as_deref(), now)
            .await?;
        let rows = sqlx::query!(
            r#"
            SELECT computer_id, kind AS "kind: TimerKind", fire_at FROM hosted_runtime_timer
            WHERE fire_at <= $1 AND computer_id = ANY($3)
            ORDER BY fire_at
            LIMIT $2
            "#,
            now,
            i64::from(limit),
            &healthy_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| DueTimer {
                computer_id: ComputerId::new_from_uuid(row.computer_id),
                kind: row.kind,
                fire_at: row.fire_at,
            })
            .collect())
    }

    #[tracing::instrument(skip(self), err)]
    async fn fire_timer(
        &self,
        timer: DueTimer,
        instance_status: Option<crate::domain::ports::InstanceStatus>,
        now: DateTime<Utc>,
    ) -> Result<Option<Computer>, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        Self::lock_host(&mut tx, timer.computer_id).await?;
        let deleted = sqlx::query!(
            r#"
            DELETE FROM hosted_runtime_timer
            WHERE computer_id = $1 AND kind = $2 AND fire_at = $3
            "#,
            timer.computer_id.as_uuid(),
            timer.kind as TimerKind,
            timer.fire_at,
        )
        .execute(&mut *tx)
        .await?;
        if deleted.rows_affected() == 0 {
            return Ok(None);
        }
        let applied = Self::apply_locked(
            &mut tx,
            timer.computer_id,
            &timer.kind.event(instance_status),
            now,
            self.policy,
        )
        .await?;
        tx.commit().await?;
        Ok(match applied {
            Some(Applied::Changed(computer)) => Some(*computer),
            // Timers deliver observations, which the lifecycle never rejects.
            Some(Applied::Rejected(_)) | None => None,
        })
    }

    #[tracing::instrument(skip(self), err)]
    async fn postpone_macrod_timers(
        &self,
        host: HostId,
        deadline: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        let healthy_ids: Vec<Uuid> = self
            .host_records(host)
            .await?
            .into_iter()
            .filter_map(|record| record.healthy().map(|computer| computer.id.as_uuid()))
            .collect();
        sqlx::query!(
            "UPDATE hosted_runtime_timer t SET fire_at = $2 FROM hosted_runtime c WHERE t.computer_id = c.id AND c.host_id = $1 AND t.kind = 'macrod_missing' AND t.computer_id = ANY($3)",
            host.into_inner(),
            deadline,
            &healthy_ids,
        ).execute(&self.pool).await?;
        Ok(())
    }

    async fn register_host(&self, registration: HostRegistration) -> Result<Host, PgComputerError> {
        self.upsert_host(registration).await
    }

    #[tracing::instrument(skip(self), err)]
    async fn heartbeat_host(
        &self,
        host: HostId,
        now: DateTime<Utc>,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            "UPDATE hosted_runtime_host SET updated_at = $2 WHERE id = $1",
            host.into_inner(),
            now,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn hosts(&self) -> Result<Vec<crate::domain::models::HostRecord>, PgComputerError> {
        self.host_rows().await
    }

    #[tracing::instrument(skip(self), err)]
    async fn hosts_awaiting_images(&self) -> Result<Vec<(HostId, DateTime<Utc>)>, PgComputerError> {
        // A handful of host rows.
        let rows = sqlx::query!(
            "SELECT id, registered_at FROM hosted_runtime_host WHERE images_staged_at IS NULL ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (HostId::new(row.id), row.registered_at))
            .collect())
    }

    #[tracing::instrument(skip(self), err)]
    async fn mark_host_images_staged(
        &self,
        host: HostId,
        now: DateTime<Utc>,
    ) -> Result<bool, PgComputerError> {
        let marked = sqlx::query!(
            "UPDATE hosted_runtime_host SET images_staged_at = $2 WHERE id = $1 AND images_staged_at IS NULL",
            host.into_inner(),
            now,
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(marked > 0)
    }

    #[tracing::instrument(skip(self), err)]
    async fn allocation(&self) -> Result<Vec<HostAllocation>, PgComputerError> {
        // The same holdings `reserve` checks: live computers and every reservation.
        let rows = sqlx::query!(
            r#"
            WITH held AS (
                SELECT host_id, vcpus, memory_gib, disk_gib
                FROM hosted_runtime WHERE (state->'phase'->>'phase') <> 'destroying'
                UNION ALL
                SELECT host_id, vcpus, memory_gib, disk_gib
                FROM computer_reservation
                UNION ALL
                -- A moving computer also holds its units on the move's other host.
                SELECT CASE WHEN computer.host_id = move.to_host THEN move.from_host ELSE move.to_host END,
                       computer.vcpus, computer.memory_gib, computer.disk_gib
                FROM computer_move move JOIN hosted_runtime computer ON computer.id = move.computer_id
                WHERE move.stage IN ('seeding', 'cutting_over', 'verifying', 'rolling_back')
            )
            SELECT
                host.id,
                host.name,
                host.awake_capacity_units,
                host.sold_capacity_units,
                COALESCE(SUM(GREATEST((held.memory_gib::BIGINT + 7) / 8, (held.vcpus::BIGINT + 3) / 4)), 0)::BIGINT AS "sold_units!",
                COALESCE(SUM(held.vcpus), 0)::BIGINT AS "vcpus!",
                COALESCE(SUM(held.memory_gib), 0)::BIGINT AS "memory_gib!",
                COALESCE(SUM(held.disk_gib), 0)::BIGINT AS "disk_gib!"
            FROM hosted_runtime_host host
            LEFT JOIN held ON held.host_id = host.id
            -- The hosts purchases are placed on; see `reserve`.
            WHERE host.admitting AND host.images_staged_at IS NOT NULL
            GROUP BY host.id
            ORDER BY host.id
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                Ok(HostAllocation {
                    host: Host {
                        id: HostId::new(row.id),
                        name: host_name(&row.name)?,
                        awake_capacity_units: u32::try_from(row.awake_capacity_units)?,
                        sold_capacity_units: u32::try_from(row.sold_capacity_units)?,
                    },
                    sold_units: u32::try_from(row.sold_units)?,
                    vcpus: u32::try_from(row.vcpus)?,
                    memory_gib: u32::try_from(row.memory_gib)?,
                    disk_gib: u32::try_from(row.disk_gib)?,
                })
            })
            .collect()
    }
}
