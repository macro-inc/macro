//! [`ReleaseChannels`] in `release_channel`, and each computer's channel and
//! applied runtime release on `hosted_runtime`. Channels are few (an
//! operator creates each), so listing them is unbounded by design.

use chrono::{DateTime, Utc};
use semver::Version;
use sqlx::PgPool;

use super::PgComputerError;
use hosted_runtimes_core::ids::{ComputerId, HostId};
use hosted_runtimes_core::ports::{ChannelResult, ReleaseChannels};
use hosted_runtimes_core::release_channel::{
    BatchPlan, ChannelName, ChannelPause, ChannelSettings, MaxUnavailableMs, NewReleaseChannel,
    PauseReason, ReleaseChannel, ReleaseChannelError, RuntimeMajor, check_release_version,
};
use hosted_runtimes_core::release_rollout::{ChannelComputer, MAX_GUEST_REFUSALS};
use hosted_runtimes_core::runtime_release::parse_version;
use hosted_runtimes_core::runtime_update::BundleIdentity;

/// The unique index that allows one default channel.
const ONE_DEFAULT_INDEX: &str = "release_channel_one_default";
/// The channel table's primary key.
const CHANNEL_KEY: &str = "release_channel_pkey";
/// `hosted_runtime.runtime_channel`'s foreign key.
const COMPUTER_CHANNEL_KEY: &str = "hosted_runtime_runtime_channel_fkey";

/// [`ReleaseChannels`] over MacroDB, for the rollout pass and the operator's
/// channel routes.
#[derive(Debug, Clone)]
pub struct PgReleaseChannels {
    pool: PgPool,
}

impl PgReleaseChannels {
    /// Store channels in `pool`'s database.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

type PgResult<T> = ChannelResult<T, PgComputerError>;

/// A `release_channel` row as selected.
struct ChannelRow {
    channel: String,
    major: i16,
    runtime_version: Option<String>,
    candidate_runtime_version: Option<String>,
    follow_newest: bool,
    batch_percents: Vec<i16>,
    pause_on_rollback: bool,
    max_unavailable_ms: Option<i32>,
    is_default: bool,
    paused_at: Option<DateTime<Utc>>,
    pause_reason: Option<String>,
    paused_notified_at: Option<DateTime<Utc>>,
    resumed_at: Option<DateTime<Utc>>,
    set_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn corrupt(error: impl std::fmt::Display) -> ReleaseChannelError<PgComputerError> {
    ReleaseChannelError::Storage(PgComputerError::Corrupt(error.to_string()))
}

fn storage(error: sqlx::Error) -> ReleaseChannelError<PgComputerError> {
    ReleaseChannelError::Storage(error.into())
}

/// The constraint a write violated, if it violated a unique or foreign key.
fn violated_constraint(error: &sqlx::Error) -> Option<&str> {
    let database = error.as_database_error()?;
    let key_violation = database.is_unique_violation() || database.is_foreign_key_violation();
    key_violation.then(|| database.constraint()).flatten()
}

fn stored_version(text: Option<String>) -> PgResult<Option<Version>> {
    text.map(|text| parse_version(&text).map_err(corrupt))
        .transpose()
}

impl TryFrom<ChannelRow> for ReleaseChannel {
    type Error = ReleaseChannelError<PgComputerError>;

    fn try_from(row: ChannelRow) -> PgResult<Self> {
        let major = u64::try_from(row.major).map_err(corrupt)?;
        let percents = row
            .batch_percents
            .into_iter()
            .map(u8::try_from)
            .collect::<Result<Vec<u8>, _>>()
            .map_err(corrupt)?;
        let max_unavailable = row
            .max_unavailable_ms
            .map(|milliseconds| {
                let milliseconds = u32::try_from(milliseconds).map_err(corrupt)?;
                MaxUnavailableMs::try_new(milliseconds).map_err(corrupt)
            })
            .transpose()?;
        let pause = match (row.paused_at, row.pause_reason) {
            (Some(at), Some(reason)) => Some(ChannelPause {
                at,
                reason: PauseReason::try_new(reason).map_err(corrupt)?,
                notified_at: row.paused_notified_at,
            }),
            (None, None) => None,
            _ => return Err(corrupt("a channel's pause time and reason disagree")),
        };
        Ok(Self {
            name: ChannelName::try_new(row.channel).map_err(corrupt)?,
            major: RuntimeMajor::try_new(major).map_err(corrupt)?,
            target: stored_version(row.runtime_version)?,
            candidate: stored_version(row.candidate_runtime_version)?,
            settings: ChannelSettings {
                follow_newest: row.follow_newest,
                batches: BatchPlan::try_new(percents).map_err(corrupt)?,
                pause_on_rollback: row.pause_on_rollback,
                max_unavailable,
                is_default: row.is_default,
            },
            pause,
            resumed_at: row.resumed_at,
            set_at: row.set_at,
            updated_at: row.updated_at,
        })
    }
}

/// A channel computer as selected.
struct ChannelComputerRow {
    id: uuid::Uuid,
    runtime_version: Option<String>,
    runtime_bundle: Option<String>,
    runtime_digest: Option<String>,
    ready: bool,
    driven: bool,
    held_since: Option<DateTime<Utc>>,
    guest_busy: bool,
    daemon_connected: bool,
}

/// The settings as stored.
struct SettingsColumns {
    batch_percents: Vec<i16>,
    max_unavailable_ms: Option<i32>,
}

impl SettingsColumns {
    fn of(settings: &ChannelSettings) -> PgResult<Self> {
        let max_unavailable_ms = settings
            .max_unavailable
            .map(|limit| i32::try_from(limit.get()))
            .transpose()
            .map_err(corrupt)?;
        Ok(Self {
            batch_percents: settings
                .batches
                .percents()
                .iter()
                .map(|percent| i16::from(*percent))
                .collect(),
            max_unavailable_ms,
        })
    }
}

impl PgReleaseChannels {
    /// [`ReleaseChannelError::NotFound`] unless `name` exists; for a
    /// conditional write that matched nothing.
    async fn require(&self, name: &ChannelName) -> PgResult<()> {
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM release_channel WHERE channel = $1) AS "found!""#,
            name.as_str(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(storage)?;
        if found {
            Ok(())
        } else {
            Err(ReleaseChannelError::NotFound(name.clone()))
        }
    }
}

impl ReleaseChannels for PgReleaseChannels {
    type Err = PgComputerError;
    type RolloutLock = sqlx::Transaction<'static, sqlx::Postgres>;

    #[tracing::instrument(name = "release_channel.list", skip_all, fields(channels = tracing::field::Empty), err)]
    async fn list(&self) -> PgResult<Vec<ReleaseChannel>> {
        let rows = sqlx::query_as!(
            ChannelRow,
            r#"
            SELECT channel, major, runtime_version, candidate_runtime_version, follow_newest,
                   batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                   paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            FROM release_channel
            ORDER BY channel
            "#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        tracing::Span::current().record("channels", rows.len());
        rows.into_iter().map(ReleaseChannel::try_from).collect()
    }

    #[tracing::instrument(name = "release_channel.get", skip_all, fields(channel = %name), err)]
    async fn get(&self, name: &ChannelName) -> PgResult<Option<ReleaseChannel>> {
        sqlx::query_as!(
            ChannelRow,
            r#"
            SELECT channel, major, runtime_version, candidate_runtime_version, follow_newest,
                   batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                   paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            FROM release_channel
            WHERE channel = $1
            "#,
            name.as_str(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        .map(ReleaseChannel::try_from)
        .transpose()
    }

    #[tracing::instrument(name = "release_channel.default", skip_all, err)]
    async fn default_channel(&self) -> PgResult<Option<ReleaseChannel>> {
        sqlx::query_as!(
            ChannelRow,
            r#"
            SELECT channel, major, runtime_version, candidate_runtime_version, follow_newest,
                   batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                   paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            FROM release_channel
            WHERE is_default
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        .map(ReleaseChannel::try_from)
        .transpose()
    }

    #[tracing::instrument(name = "release_channel.create", skip_all, fields(channel = %channel.name), err)]
    async fn create(
        &self,
        channel: NewReleaseChannel,
        now: DateTime<Utc>,
    ) -> PgResult<ReleaseChannel> {
        let columns = SettingsColumns::of(&channel.settings)?;
        let major = i16::try_from(channel.major.get()).map_err(corrupt)?;
        let inserted = sqlx::query_as!(
            ChannelRow,
            r#"
            INSERT INTO release_channel
                (channel, major, follow_newest, batch_percents, pause_on_rollback,
                 max_unavailable_ms, is_default, set_at, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
            RETURNING channel, major, runtime_version, candidate_runtime_version, follow_newest,
                      batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                      paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            "#,
            channel.name.as_str(),
            major,
            channel.settings.follow_newest,
            &columns.batch_percents,
            channel.settings.pause_on_rollback,
            columns.max_unavailable_ms,
            channel.settings.is_default,
            now,
        )
        .fetch_one(&self.pool)
        .await;
        match inserted {
            Ok(row) => ReleaseChannel::try_from(row),
            Err(error) => match violated_constraint(&error) {
                Some(CHANNEL_KEY) => Err(ReleaseChannelError::Exists(channel.name)),
                Some(ONE_DEFAULT_INDEX) => Err(ReleaseChannelError::DefaultTaken),
                _ => Err(storage(error)),
            },
        }
    }

    #[tracing::instrument(name = "release_channel.update_settings", skip_all, fields(channel = %name), err)]
    async fn update_settings(
        &self,
        name: &ChannelName,
        read: &ChannelSettings,
        settings: &ChannelSettings,
        now: DateTime<Utc>,
    ) -> PgResult<ReleaseChannel> {
        let columns = SettingsColumns::of(settings)?;
        let read_columns = SettingsColumns::of(read)?;
        // Only while the settings are still the ones the caller read: a
        // concurrent edit is refused, not silently undone.
        let updated = sqlx::query_as!(
            ChannelRow,
            r#"
            UPDATE release_channel
            SET follow_newest = $2, batch_percents = $3, pause_on_rollback = $4,
                max_unavailable_ms = $5, is_default = $6, updated_at = $7
            WHERE channel = $1
              AND follow_newest = $8 AND batch_percents = $9 AND pause_on_rollback = $10
              AND max_unavailable_ms IS NOT DISTINCT FROM $11 AND is_default = $12
            RETURNING channel, major, runtime_version, candidate_runtime_version, follow_newest,
                      batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                      paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            "#,
            name.as_str(),
            settings.follow_newest,
            &columns.batch_percents,
            settings.pause_on_rollback,
            columns.max_unavailable_ms,
            settings.is_default,
            now,
            read.follow_newest,
            &read_columns.batch_percents,
            read.pause_on_rollback,
            read_columns.max_unavailable_ms,
            read.is_default,
        )
        .fetch_optional(&self.pool)
        .await;
        match updated {
            Ok(Some(row)) => ReleaseChannel::try_from(row),
            // No row matched: tell a missing channel from a changed one.
            Ok(None) => match self.get(name).await? {
                None => Err(ReleaseChannelError::NotFound(name.clone())),
                Some(_) => Err(ReleaseChannelError::Changed(name.clone())),
            },
            Err(error) if violated_constraint(&error) == Some(ONE_DEFAULT_INDEX) => {
                Err(ReleaseChannelError::DefaultTaken)
            }
            Err(error) => Err(storage(error)),
        }
    }

    #[tracing::instrument(name = "release_channel.set_candidate", skip_all, fields(channel = %name, version = %version), err)]
    async fn set_candidate(
        &self,
        name: &ChannelName,
        version: &Version,
        now: DateTime<Utc>,
    ) -> PgResult<ReleaseChannel> {
        check_release_version(version)?;
        // A channel's major never changes, so checking it before the write
        // cannot race; the table's check holds the same rule.
        let channel = self
            .get(name)
            .await?
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        if !channel.major.includes(version) {
            return Err(ReleaseChannelError::WrongMajor {
                channel: channel.name,
                major: channel.major,
                version: version.clone(),
            });
        }
        let row = sqlx::query_as!(
            ChannelRow,
            r#"
            UPDATE release_channel
            SET candidate_runtime_version = $2, updated_at = $3
            WHERE channel = $1
            RETURNING channel, major, runtime_version, candidate_runtime_version, follow_newest,
                      batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                      paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            "#,
            name.as_str(),
            version.to_string(),
            now,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        ReleaseChannel::try_from(row)
    }

    #[tracing::instrument(name = "release_channel.set_target", skip_all, fields(channel = %name, version = %version), err)]
    async fn set_target(
        &self,
        name: &ChannelName,
        expected: Option<&Version>,
        version: &Version,
        now: DateTime<Utc>,
    ) -> PgResult<ReleaseChannel> {
        check_release_version(version)?;
        let channel = self
            .get(name)
            .await?
            .ok_or_else(|| ReleaseChannelError::NotFound(name.clone()))?;
        // The target may be of any major: the channel's major moves with it
        // (the table's check ties the two), and the guest updater refuses a
        // bundle its brain can't run (exit 6).
        let major =
            RuntimeMajor::try_new(version.major).map_err(|_| ReleaseChannelError::WrongMajor {
                channel: channel.name.clone(),
                major: channel.major,
                version: version.clone(),
            })?;
        let major = i16::try_from(major.get()).map_err(|_| ReleaseChannelError::WrongMajor {
            channel: channel.name.clone(),
            major: channel.major,
            version: version.clone(),
        })?;
        let row = sqlx::query_as!(
            ChannelRow,
            r#"
            UPDATE release_channel
            SET runtime_version = $2, candidate_runtime_version = NULL, major = $5,
                set_at = $3, updated_at = $3
            WHERE channel = $1 AND runtime_version IS NOT DISTINCT FROM $4
            RETURNING channel, major, runtime_version, candidate_runtime_version, follow_newest,
                      batch_percents, pause_on_rollback, max_unavailable_ms, is_default,
                      paused_at, pause_reason, paused_notified_at, resumed_at, set_at, updated_at
            "#,
            name.as_str(),
            version.to_string(),
            now,
            expected.map(ToString::to_string),
            major,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        // The channel was there a moment ago and channels are never deleted:
        // its target moved.
        .ok_or_else(|| ReleaseChannelError::Changed(name.clone()))?;
        ReleaseChannel::try_from(row)
    }

    #[tracing::instrument(name = "release_channel.promote_candidate", skip_all, fields(channel = %read.name, version = %candidate), err)]
    async fn promote_candidate(
        &self,
        read: &ReleaseChannel,
        candidate: &Version,
        now: DateTime<Utc>,
    ) -> PgResult<bool> {
        check_release_version(candidate)?;
        let promoted = sqlx::query!(
            r#"
            UPDATE release_channel
            SET runtime_version = candidate_runtime_version,
                candidate_runtime_version = NULL,
                set_at = $3,
                updated_at = $3
            WHERE channel = $1 AND candidate_runtime_version = $2
              AND paused_at IS NULL AND updated_at = $4
              AND runtime_version IS NOT DISTINCT FROM $5
            "#,
            read.name.as_str(),
            candidate.to_string(),
            now,
            read.updated_at,
            read.target.as_ref().map(ToString::to_string),
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?
        .rows_affected();
        if promoted == 0 {
            self.require(&read.name).await?;
        }
        Ok(promoted > 0)
    }

    #[tracing::instrument(name = "release_channel.halt", skip_all, fields(channel = %read.name), err)]
    async fn halt(
        &self,
        read: &ReleaseChannel,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> PgResult<bool> {
        let halted = sqlx::query!(
            r#"
            UPDATE release_channel
            SET paused_at = $3, pause_reason = $2, paused_notified_at = NULL, updated_at = $3
            WHERE channel = $1 AND paused_at IS NULL AND updated_at = $4
              AND runtime_version IS NOT DISTINCT FROM $5
              AND candidate_runtime_version IS NOT DISTINCT FROM $6
            "#,
            read.name.as_str(),
            reason.as_str(),
            now,
            read.updated_at,
            read.target.as_ref().map(ToString::to_string),
            read.candidate.as_ref().map(ToString::to_string),
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?
        .rows_affected();
        if halted == 0 {
            self.require(&read.name).await?;
        }
        Ok(halted > 0)
    }

    #[tracing::instrument(name = "release_channel.pause", skip_all, fields(channel = %name), err)]
    async fn pause(
        &self,
        name: &ChannelName,
        reason: &PauseReason,
        now: DateTime<Utc>,
    ) -> PgResult<bool> {
        let paused = sqlx::query!(
            r#"
            UPDATE release_channel
            SET paused_at = $3, pause_reason = $2, paused_notified_at = NULL, updated_at = $3
            WHERE channel = $1 AND paused_at IS NULL
            "#,
            name.as_str(),
            reason.as_str(),
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?
        .rows_affected();
        if paused == 0 {
            self.require(name).await?;
        }
        Ok(paused > 0)
    }

    #[tracing::instrument(name = "release_channel.mark_pause_notified", skip_all, fields(channel = %name), err)]
    async fn mark_pause_notified(
        &self,
        name: &ChannelName,
        paused_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> PgResult<bool> {
        let marked = sqlx::query!(
            r#"
            UPDATE release_channel
            SET paused_notified_at = $3, updated_at = $3
            WHERE channel = $1 AND paused_at = $2 AND paused_notified_at IS NULL
            "#,
            name.as_str(),
            paused_at,
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?
        .rows_affected();
        if marked == 0 {
            self.require(name).await?;
        }
        Ok(marked > 0)
    }

    #[tracing::instrument(name = "release_channel.unpause", skip_all, fields(channel = %name), err)]
    async fn unpause(&self, name: &ChannelName, now: DateTime<Utc>) -> PgResult<bool> {
        let unpaused = sqlx::query!(
            r#"
            UPDATE release_channel
            SET paused_at = NULL, pause_reason = NULL, paused_notified_at = NULL,
                resumed_at = $2, updated_at = $2
            WHERE channel = $1 AND paused_at IS NOT NULL
            "#,
            name.as_str(),
            now,
        )
        .execute(&self.pool)
        .await
        .map_err(storage)?
        .rows_affected();
        if unpaused == 0 {
            self.require(name).await?;
        }
        Ok(unpaused > 0)
    }

    #[tracing::instrument(name = "release_channel.set_computer_channel", skip_all, fields(computer_id = %computer, channel = channel.map(ChannelName::as_str)), err)]
    async fn set_computer_channel(
        &self,
        computer: ComputerId,
        channel: Option<&ChannelName>,
    ) -> PgResult<Option<ChannelName>> {
        // The subquery locks the row and reads the channel it had before
        // the update, which RETURNING alone cannot see.
        let updated = sqlx::query_scalar!(
            r#"
            UPDATE hosted_runtime computer
            SET runtime_channel = $2
            FROM (
                SELECT id, runtime_channel FROM hosted_runtime WHERE id = $1 FOR UPDATE
            ) previous
            WHERE computer.id = previous.id
            RETURNING previous.runtime_channel
            "#,
            computer.as_uuid(),
            channel.map(ChannelName::as_str),
        )
        .fetch_optional(&self.pool)
        .await;
        match updated {
            Ok(Some(previous)) => previous
                .map(|name| ChannelName::try_new(name).map_err(corrupt))
                .transpose(),
            Ok(None) => Err(ReleaseChannelError::UnknownComputer(computer)),
            Err(error) => match (violated_constraint(&error), channel) {
                (Some(COMPUTER_CHANNEL_KEY), Some(channel)) => {
                    Err(ReleaseChannelError::NotFound(channel.clone()))
                }
                _ => Err(storage(error)),
            },
        }
    }

    #[tracing::instrument(name = "release_channel.computers", skip_all, fields(channel = %name, is_default, computers = tracing::field::Empty), err)]
    async fn channel_computers(
        &self,
        name: &ChannelName,
        is_default: bool,
        hosts: &[HostId],
    ) -> PgResult<Vec<ChannelComputer>> {
        let hosts = super::runtime_updates::host_ids(hosts);
        // Two statements, so a named channel's plan reads the
        // runtime_channel index; the default channel has most of the fleet.
        // Held: a needs_operator hold not cleared, or an update the update
        // pass has not settled 30 minutes past its deadline (it expires one
        // at the deadline; held since then). A stuck update that later
        // settles as needs_operator keeps the time it was first held, so one
        // incident pages once.
        let rows = if is_default {
            // The fleet-wide read's cost estimate crosses the JIT threshold,
            // and compiling it costs ten times the read itself.
            let mut tx = self.pool.begin().await.map_err(storage)?;
            sqlx::query!("SET LOCAL jit = off")
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
            let rows = sqlx::query_as!(
                ChannelComputerRow,
                r#"
                SELECT computer.id, computer.runtime_version, computer.runtime_bundle,
                       computer.runtime_digest,
                       (computer.state->'phase'->>'phase' = 'running'
                        AND computer.hibernated_at IS NULL) AS "ready!",
                       computer.host_id = ANY($2) AS "driven!",
                       (
                           SELECT max(CASE WHEN held.outcome = 'needs_operator'
                                           THEN LEAST(COALESCE(held.finished_at, held.deadline_at), held.deadline_at + interval '30 minutes')
                                           ELSE held.deadline_at + interval '30 minutes' END)
                           FROM agent_runtime_update held
                           WHERE held.computer_id = computer.id
                             AND ((held.outcome = 'needs_operator' AND held.cleared_at IS NULL)
                                  OR (held.outcome IS NULL
                                      AND held.deadline_at < now() - interval '30 minutes'))
                       ) AS held_since,
                       EXISTS (
                           SELECT 1 FROM hosted_runtime_guest_command command
                           WHERE command.computer_id = computer.id
                             AND command.outcome_at IS NULL
                             AND command.capability IN ('runtimeInstall', 'runtimeUpdate')
                             AND command.sent_at + command.deadline_ms * interval '1 millisecond' > now()
                       ) AS "guest_busy!",
                       COALESCE((computer.state->>'daemon_connected')::boolean, false)
                           AS "daemon_connected!"
                FROM hosted_runtime computer
                WHERE computer.agent_user_id IS NOT NULL
                  AND (computer.runtime_channel IS NULL OR computer.runtime_channel = $1)
                  AND computer.state->'phase'->>'phase' <> 'destroying'
                "#,
                name.as_str(),
                &hosts,
            )
            .fetch_all(&mut *tx)
            .await;
            tx.commit().await.map_err(storage)?;
            rows
        } else {
            sqlx::query_as!(
                ChannelComputerRow,
                r#"
                SELECT computer.id, computer.runtime_version, computer.runtime_bundle,
                       computer.runtime_digest,
                       (computer.state->'phase'->>'phase' = 'running'
                        AND computer.hibernated_at IS NULL) AS "ready!",
                       computer.host_id = ANY($2) AS "driven!",
                       (
                           SELECT max(CASE WHEN held.outcome = 'needs_operator'
                                           THEN LEAST(COALESCE(held.finished_at, held.deadline_at), held.deadline_at + interval '30 minutes')
                                           ELSE held.deadline_at + interval '30 minutes' END)
                           FROM agent_runtime_update held
                           WHERE held.computer_id = computer.id
                             AND ((held.outcome = 'needs_operator' AND held.cleared_at IS NULL)
                                  OR (held.outcome IS NULL
                                      AND held.deadline_at < now() - interval '30 minutes'))
                       ) AS held_since,
                       EXISTS (
                           SELECT 1 FROM hosted_runtime_guest_command command
                           WHERE command.computer_id = computer.id
                             AND command.outcome_at IS NULL
                             AND command.capability IN ('runtimeInstall', 'runtimeUpdate')
                             AND command.sent_at + command.deadline_ms * interval '1 millisecond' > now()
                       ) AS "guest_busy!",
                       COALESCE((computer.state->>'daemon_connected')::boolean, false)
                           AS "daemon_connected!"
                FROM hosted_runtime computer
                WHERE computer.runtime_channel = $1
                  AND computer.agent_user_id IS NOT NULL
                  AND computer.state->'phase'->>'phase' <> 'destroying'
                "#,
                name.as_str(),
                &hosts,
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(storage)?;
        tracing::Span::current().record("computers", rows.len());
        rows.into_iter()
            .map(|row| {
                Ok(ChannelComputer {
                    id: ComputerId::new_from_uuid(row.id),
                    running: super::running_runtime(
                        row.runtime_bundle,
                        row.runtime_digest,
                        row.runtime_version,
                    )
                    .map_err(ReleaseChannelError::Storage)?,
                    ready: row.ready,
                    driven: row.driven,
                    held_since: row.held_since,
                    guest_busy: row.guest_busy,
                    daemon_connected: row.daemon_connected,
                })
            })
            .collect()
    }

    #[tracing::instrument(name = "release_channel.rollout_pending", skip_all, fields(channel = %name, is_default, %version, pending = tracing::field::Empty), err)]
    async fn rollout_pending(
        &self,
        name: &ChannelName,
        is_default: bool,
        version: &Version,
        bundle: &BundleIdentity,
        resumed_at: Option<DateTime<Utc>>,
        hosts: &[HostId],
    ) -> PgResult<bool> {
        let hosts = super::runtime_updates::host_ids(hosts);
        // Stops at the first computer with work, so it reads the whole
        // channel only when there is none: in the steady state, and then
        // instead of the computers' and attempts' rows.
        let version = version.to_string();
        let refusals = i64::try_from(MAX_GUEST_REFUSALS).unwrap_or(i64::MAX);
        // Its cost estimate, inflated by the per-computer skip check, crosses
        // the JIT threshold, and compiling costs far more than the check.
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query!("SET LOCAL jit = off")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        let pending = if is_default {
            sqlx::query_scalar!(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM hosted_runtime computer
                    WHERE computer.agent_user_id IS NOT NULL
                      AND (computer.runtime_channel IS NULL OR computer.runtime_channel = $1)
                      AND computer.state->'phase'->>'phase' = 'running'
                      AND computer.hibernated_at IS NULL AND computer.host_id = ANY($5)
                      -- One without its daemon sits the rollout out.
                      AND (computer.state->>'daemon_connected')::boolean IS TRUE
                      AND (computer.runtime_bundle, computer.runtime_digest)
                          IS DISTINCT FROM ($6::text, $7::text)
                      AND NOT EXISTS (
                          -- Skipped for the release, as the rollout skips it:
                          -- its latest try was incompatible, or its last $3
                          -- tries (deferrals and abandons aside) were refusals.
                          SELECT 1 FROM (
                              SELECT tried.id, tried.outcome
                              FROM agent_runtime_update tried
                              WHERE tried.computer_id = computer.id AND tried.channel = $1
                                AND tried.release_version = $2 AND tried.outcome IS NOT NULL
                                AND tried.deferred_at IS NULL AND tried.outcome <> 'abandoned'
                              ORDER BY tried.id DESC LIMIT $3
                          ) latest
                          HAVING (array_agg(latest.outcome ORDER BY latest.id DESC))[1] = 'incompatible'
                              OR count(*) FILTER (WHERE latest.outcome = 'refused') >= $3
                      )
                ) OR EXISTS (
                    SELECT 1 FROM agent_runtime_update
                    WHERE channel = $1 AND release_version = $2 AND outcome IS NULL
                ) OR EXISTS (
                    -- A computer newly held since the channel resumed.
                    SELECT 1 FROM agent_runtime_update held
                    JOIN hosted_runtime computer ON computer.id = held.computer_id
                    WHERE computer.agent_user_id IS NOT NULL
                      AND (computer.runtime_channel IS NULL OR computer.runtime_channel = $1)
                      AND computer.state->'phase'->>'phase' <> 'destroying'
                      AND EXISTS (SELECT 1 FROM hosted_runtime_host host WHERE host.id = computer.host_id)
                      -- A member of this rollout, as the planner counts one.
                      AND ((computer.runtime_bundle, computer.runtime_digest)
                               IS DISTINCT FROM ($6::text, $7::text)
                           OR EXISTS (SELECT 1 FROM agent_runtime_update attempt
                                      WHERE attempt.computer_id = computer.id
                                        AND attempt.channel = $1 AND attempt.release_version = $2))
                      AND ((held.outcome = 'needs_operator' AND held.cleared_at IS NULL
                            AND LEAST(COALESCE(held.finished_at, held.deadline_at), held.deadline_at + interval '30 minutes')
                                > COALESCE($4::timestamptz, '-infinity'))
                           OR (held.outcome IS NULL
                               AND held.deadline_at < now() - interval '30 minutes'
                               AND held.deadline_at + interval '30 minutes'
                                   > COALESCE($4::timestamptz, '-infinity')))
                ) AS "pending!"
                "#,
                name.as_str(),
                version,
                refusals,
                resumed_at,
                &hosts,
                bundle.commit,
                bundle.digest,
            )
            .fetch_one(&mut *tx)
            .await
        } else {
            sqlx::query_scalar!(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM hosted_runtime computer
                    WHERE computer.runtime_channel = $1
                      AND computer.agent_user_id IS NOT NULL
                      AND computer.state->'phase'->>'phase' = 'running'
                      AND computer.hibernated_at IS NULL AND computer.host_id = ANY($5)
                      -- One without its daemon sits the rollout out.
                      AND (computer.state->>'daemon_connected')::boolean IS TRUE
                      AND (computer.runtime_bundle, computer.runtime_digest)
                          IS DISTINCT FROM ($6::text, $7::text)
                      AND NOT EXISTS (
                          -- Skipped for the release, as the rollout skips it:
                          -- its latest try was incompatible, or its last $3
                          -- tries (deferrals and abandons aside) were refusals.
                          SELECT 1 FROM (
                              SELECT tried.id, tried.outcome
                              FROM agent_runtime_update tried
                              WHERE tried.computer_id = computer.id AND tried.channel = $1
                                AND tried.release_version = $2 AND tried.outcome IS NOT NULL
                                AND tried.deferred_at IS NULL AND tried.outcome <> 'abandoned'
                              ORDER BY tried.id DESC LIMIT $3
                          ) latest
                          HAVING (array_agg(latest.outcome ORDER BY latest.id DESC))[1] = 'incompatible'
                              OR count(*) FILTER (WHERE latest.outcome = 'refused') >= $3
                      )
                ) OR EXISTS (
                    SELECT 1 FROM agent_runtime_update
                    WHERE channel = $1 AND release_version = $2 AND outcome IS NULL
                ) OR EXISTS (
                    -- A computer newly held since the channel resumed.
                    SELECT 1 FROM agent_runtime_update held
                    JOIN hosted_runtime computer ON computer.id = held.computer_id
                    WHERE computer.runtime_channel = $1 AND computer.agent_user_id IS NOT NULL
                      AND computer.state->'phase'->>'phase' <> 'destroying'
                      AND EXISTS (SELECT 1 FROM hosted_runtime_host host WHERE host.id = computer.host_id)
                      -- A member of this rollout, as the planner counts one.
                      AND ((computer.runtime_bundle, computer.runtime_digest)
                               IS DISTINCT FROM ($6::text, $7::text)
                           OR EXISTS (SELECT 1 FROM agent_runtime_update attempt
                                      WHERE attempt.computer_id = computer.id
                                        AND attempt.channel = $1 AND attempt.release_version = $2))
                      AND ((held.outcome = 'needs_operator' AND held.cleared_at IS NULL
                            AND LEAST(COALESCE(held.finished_at, held.deadline_at), held.deadline_at + interval '30 minutes')
                                > COALESCE($4::timestamptz, '-infinity'))
                           OR (held.outcome IS NULL
                               AND held.deadline_at < now() - interval '30 minutes'
                               AND held.deadline_at + interval '30 minutes'
                                   > COALESCE($4::timestamptz, '-infinity')))
                ) AS "pending!"
                "#,
                name.as_str(),
                version,
                refusals,
                resumed_at,
                &hosts,
                bundle.commit,
                bundle.digest,
            )
            .fetch_one(&mut *tx)
            .await
        }
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        tracing::Span::current().record("pending", pending);
        Ok(pending)
    }

    #[tracing::instrument(name = "release_channel.lock_rollout", skip_all, fields(channel = %name, locked = tracing::field::Empty), err)]
    async fn lock_rollout(
        &self,
        name: &ChannelName,
    ) -> PgResult<Option<sqlx::Transaction<'static, sqlx::Postgres>>> {
        // A transaction-scoped lock, so a guard dropped without a commit
        // (a pass that failed or was cancelled) releases it as the
        // transaction rolls back. The claim of a rollout's update tries
        // the same key (`runtime_updates.rs`).
        let mut guard = self.pool.begin().await.map_err(storage)?;
        let locked = sqlx::query_scalar!(
            r#"SELECT pg_try_advisory_xact_lock(hashtextextended('release-rollout:' || $1, 0)) AS "locked!""#,
            name.as_str(),
        )
        .fetch_one(&mut *guard)
        .await
        .map_err(storage)?;
        tracing::Span::current().record("locked", locked);
        Ok(locked.then_some(guard))
    }
}
