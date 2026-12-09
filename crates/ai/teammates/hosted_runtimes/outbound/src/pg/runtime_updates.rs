//! Lease storage and the database fence shared by image and runtime updates.

use super::{PgComputerError, PgComputerRepo, Tx};
use chrono::{DateTime, Duration, Utc};
use hosted_runtimes_core::ids::{ComputerId, HostId};
use hosted_runtimes_core::release_channel::ChannelName;
use hosted_runtimes_core::release_rollout::{
    RolloutAttempt, RolloutBatch, RolloutScope, RolloutStart,
};
use hosted_runtimes_core::runtime_release::parse_version;

/// `hosts` as the uuids a `host_id = ANY(...)` filter binds.
pub(super) fn host_ids(hosts: &[HostId]) -> Vec<uuid::Uuid> {
    hosts.iter().copied().map(HostId::into_inner).collect()
}

/// A claimed update's rollout tag, as stored.
fn rollout_batch(
    channel: Option<String>,
    version: Option<String>,
    batch: Option<i16>,
) -> Result<Option<RolloutBatch>, PgComputerError> {
    let corrupt = || PgComputerError::Corrupt("invalid runtime update rollout".to_owned());
    match (channel, version, batch) {
        (Some(channel), Some(version), Some(batch)) => Ok(Some(RolloutBatch {
            channel: ChannelName::try_new(channel).map_err(|_| corrupt())?,
            version: parse_version(&version).map_err(|_| corrupt())?,
            batch: u8::try_from(batch).map_err(|_| corrupt())?,
        })),
        (None, None, None) => Ok(None),
        _ => Err(corrupt()),
    }
}
use hosted_runtimes_core::runtime_update::{
    BACK_ONLINE_WINDOW, RuntimeBundle, RuntimeUpdate, RuntimeUpdateAbandoned,
    RuntimeUpdateDowntime, RuntimeUpdateHoldCleared, RuntimeUpdateOutcome, RuntimeUpdateProgress,
    RuntimeUpdateResult, RuntimeUpdates,
};
use uuid::Uuid;

impl PgComputerRepo {
    pub(super) async fn runtime_update_pending(
        tx: &mut Tx<'_>,
        computer: ComputerId,
        allow_image_recovery: bool,
    ) -> Result<bool, PgComputerError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM agent_runtime_update WHERE computer_id = $1
                AND (outcome IS NULL OR ($2 IS FALSE AND outcome = 'needs_operator' AND cleared_at IS NULL))
            ) AS "pending!""#,
            computer.as_uuid(),
            allow_image_recovery,
        )
        .fetch_one(&mut **tx)
        .await?)
    }

    /// Record `bundle` for `computer` when it is an eligible, unheld
    /// teammate on one of `hosts`, the hosts a control plane drives (only
    /// those claim updates), tagged with `rollout` when a rollout starts it.
    /// A rollout start also needs the computer still on the rollout's
    /// channel (`is_default`: the channel is the default one, which also has
    /// the computers without a channel); the CLI's does not.
    async fn insert_runtime_update(
        tx: &mut Tx<'_>,
        computer: ComputerId,
        bundle: &RuntimeBundle,
        rollout: Option<(&RolloutBatch, bool)>,
        hosts: &[HostId],
    ) -> Result<Option<Uuid>, PgComputerError> {
        let (rollout, is_default) = match rollout {
            Some((rollout, is_default)) => (Some(rollout), is_default),
            None => (None, false),
        };
        // The row lock is shared with move creation, the image pass's
        // transition into its held phase and pinning the computer to a
        // channel. Read competing operations in the next statement to see
        // commits from other holders of that lock.
        let eligible = sqlx::query_scalar!(
            r#"
            SELECT computer.id FROM hosted_runtime computer
            WHERE computer.id = $1 AND computer.agent_user_id IS NOT NULL
              AND computer.hibernated_at IS NULL AND computer.host_id = ANY($4)
              AND computer.state->'phase'->>'phase' = 'running'
              AND ($2::text IS NULL OR computer.runtime_channel = $2
                   OR ($3 AND computer.runtime_channel IS NULL))
            FOR UPDATE OF computer
            "#,
            computer.as_uuid(),
            rollout.map(|rollout| rollout.channel.as_str()),
            is_default,
            &host_ids(hosts),
        )
        .fetch_optional(&mut **tx)
        .await?;
        if eligible.is_none() {
            return Ok(None);
        }
        let batch = rollout.map(|rollout| i16::from(rollout.batch));
        Ok(sqlx::query_scalar!(
            r#"
            INSERT INTO agent_runtime_update
                (computer_id, version, digest, source_url, id, channel, release_version, batch)
            SELECT $1, $2, $3, $4, $5, $6, $7, $8
            WHERE NOT EXISTS (
                SELECT 1 FROM computer_move WHERE computer_id = $1
                  AND stage IN ('seeding', 'cutting_over', 'verifying', 'rolling_back')
            ) AND NOT EXISTS (
                SELECT 1 FROM image_upgrade_computer plan
                JOIN image_upgrade batch ON batch.id = plan.upgrade_id
                WHERE plan.computer_id = $1 AND batch.finished_at IS NULL
                  AND plan.state IN ('replacing', 'verifying', 'rolling_back')
            )
            ON CONFLICT (computer_id)
            WHERE outcome IS NULL OR (outcome = 'needs_operator' AND cleared_at IS NULL)
            DO NOTHING
            RETURNING id
            "#,
            computer.as_uuid(),
            bundle.version,
            bundle.digest,
            bundle.url,
            Uuid::now_v7(),
            rollout.map(|rollout| rollout.channel.as_str()),
            rollout.map(|rollout| rollout.version.to_string()),
            batch,
        )
        .fetch_optional(&mut **tx)
        .await?)
    }
}

impl RuntimeUpdates for PgComputerRepo {
    type Err = PgComputerError;

    #[tracing::instrument(name = "computer.runtime_update.request", skip_all, fields(%computer), err)]
    async fn request_runtime_update(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
        hosts: &[HostId],
    ) -> Result<Option<Uuid>, PgComputerError> {
        if !bundle.well_formed() {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await?;
        let id = Self::insert_runtime_update(&mut tx, computer, bundle, None, hosts).await?;
        tx.commit().await?;
        Ok(id)
    }

    #[tracing::instrument(
        name = "computer.runtime_update.request_rollout",
        skip_all,
        fields(
            channel = %scope.channel,
            version = %scope.version,
            through,
            max_in_flight,
            requested = starts.len(),
            started = tracing::field::Empty,
        ),
        err
    )]
    async fn request_rollout_updates(
        &self,
        scope: &RolloutScope,
        through: u32,
        max_in_flight: u32,
        starts: &[RolloutStart],
        hosts: &[HostId],
    ) -> Result<Vec<ComputerId>, PgComputerError> {
        let version = scope.version.to_string();
        let mut tx = self.pool.begin().await?;
        // The channel row lock serializes starts on the channel, so the
        // counts below see every start committed before these. NO KEY
        // UPDATE leaves the KEY SHARE that pinning a computer to the channel
        // takes free, so a pin (computer row, then channel) cannot deadlock
        // with this (channel, then computer rows).
        let is_default = sqlx::query_scalar!(
            r#"
            SELECT is_default FROM release_channel
            WHERE channel = $1 AND paused_at IS NULL
              AND COALESCE(candidate_runtime_version, runtime_version) = $2
              AND updated_at = $3
            FOR NO KEY UPDATE
            "#,
            scope.channel.as_str(),
            version,
            scope.revision,
        )
        .fetch_optional(&mut *tx)
        .await?;
        // Membership follows the locked row, not the plan's read: the
        // default may have moved since.
        let Some(is_default) = is_default else {
            return Ok(Vec::new());
        };
        // Read once per pass: computers of the channel the rollout holds
        // (one that left the channel or is being destroyed no longer fills
        // a batch), its unsettled updates and which of these computers it
        // already holds. Each insert rechecks membership under the
        // computer's row lock.
        let computers: Vec<Uuid> = starts
            .iter()
            .map(|start| start.computer.as_uuid())
            .collect();
        let counts = sqlx::query!(
            r#"
            SELECT
                (SELECT count(DISTINCT attempt.computer_id)
                 FROM agent_runtime_update attempt
                 JOIN hosted_runtime computer ON computer.id = attempt.computer_id
                 WHERE attempt.channel = $1 AND attempt.release_version = $2
                   AND computer.agent_user_id IS NOT NULL
                   AND computer.state->'phase'->>'phase' <> 'destroying'
                   AND (computer.runtime_channel = $1
                        OR ($3 AND computer.runtime_channel IS NULL))) AS "members!",
                (SELECT count(*) FROM agent_runtime_update
                 WHERE channel = $1 AND release_version = $2 AND outcome IS NULL) AS "in_flight!"
            "#,
            scope.channel.as_str(),
            version,
            is_default,
        )
        .fetch_one(&mut *tx)
        .await?;
        // Each start's computer's newest attempt of this rollout: a start
        // planned from another is stale (an attempt finished as
        // incompatible, say, or one started since).
        let mut newest: std::collections::HashMap<Uuid, Uuid> = sqlx::query!(
            r#"
            SELECT DISTINCT ON (computer_id) computer_id, id
            FROM agent_runtime_update
            WHERE channel = $1 AND release_version = $2 AND computer_id = ANY($3)
            ORDER BY computer_id, id DESC
            "#,
            scope.channel.as_str(),
            version,
            &computers,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| (row.computer_id, row.id))
        .collect();
        let mut members = counts.members;
        let mut in_flight = counts.in_flight;

        let mut started = Vec::new();
        for start in starts {
            if in_flight >= i64::from(max_in_flight) {
                break;
            }
            let seen = newest.get(&start.computer.as_uuid()).copied();
            let new = seen.is_none();
            let refused = seen != start.after
                || (new && members >= i64::from(through))
                || !start.bundle.well_formed();
            if refused {
                continue;
            }
            let rollout = RolloutBatch {
                channel: scope.channel.clone(),
                version: scope.version.clone(),
                batch: start.batch,
            };
            let id = Self::insert_runtime_update(
                &mut tx,
                start.computer,
                &start.bundle,
                Some((&rollout, is_default)),
                hosts,
            )
            .await?;
            if let Some(id) = id {
                in_flight += 1;
                if new {
                    members += 1;
                }
                newest.insert(start.computer.as_uuid(), id);
                started.push(start.computer);
            }
        }
        tx.commit().await?;
        tracing::Span::current().record("started", started.len());
        Ok(started)
    }

    #[tracing::instrument(name = "computer.runtime_update.rollout_attempts", skip_all, fields(%channel, %version, attempts = tracing::field::Empty), err)]
    async fn rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
    ) -> Result<Vec<RolloutAttempt>, PgComputerError> {
        // One rollout's attempts: a few per computer on the channel. The
        // domain orders them.
        let rows = sqlx::query_as!(
            AttemptRow,
            r#"
            SELECT attempt.id, attempt.computer_id, attempt.batch AS "batch!",
                   attempt.outcome, attempt.finished_at, attempt.fenced_at,
                   attempt.back_online_at, attempt.deferred_at IS NOT NULL AS "deferred!",
                   EXISTS (
                       SELECT 1 FROM agent_runtime_update later
                       WHERE later.computer_id = attempt.computer_id
                         AND later.id > attempt.id AND later.outcome = 'applied'
                   ) AS "superseded!",
                   COALESCE(attempt.finished_at < computer.image_changed_at, false)
                       AS "before_image!"
            FROM agent_runtime_update attempt
            JOIN hosted_runtime computer ON computer.id = attempt.computer_id
            WHERE attempt.channel = $1 AND attempt.release_version = $2
            "#,
            channel.as_str(),
            version.to_string(),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("attempts", rows.len());
        rows.into_iter().map(AttemptRow::into_attempt).collect()
    }

    #[tracing::instrument(name = "computer.runtime_update.computer_rollout_attempts", skip_all, fields(%channel, %version, computer_id = %computer, attempts = tracing::field::Empty), err)]
    async fn computer_rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
        computer: ComputerId,
    ) -> Result<Vec<RolloutAttempt>, PgComputerError> {
        // One computer's history through agent_runtime_update_computer: a few
        // rows per release it ever took.
        let rows = sqlx::query_as!(
            AttemptRow,
            r#"
            SELECT attempt.id, attempt.computer_id, attempt.batch AS "batch!",
                   attempt.outcome, attempt.finished_at, attempt.fenced_at,
                   attempt.back_online_at, attempt.deferred_at IS NOT NULL AS "deferred!",
                   EXISTS (
                       SELECT 1 FROM agent_runtime_update later
                       WHERE later.computer_id = attempt.computer_id
                         AND later.id > attempt.id AND later.outcome = 'applied'
                   ) AS "superseded!",
                   COALESCE(attempt.finished_at < computer.image_changed_at, false)
                       AS "before_image!"
            FROM agent_runtime_update attempt
            JOIN hosted_runtime computer ON computer.id = attempt.computer_id
            WHERE attempt.computer_id = $3
              AND attempt.channel = $1 AND attempt.release_version = $2
            "#,
            channel.as_str(),
            version.to_string(),
            computer.as_uuid(),
        )
        .fetch_all(&self.pool)
        .await?;
        tracing::Span::current().record("attempts", rows.len());
        rows.into_iter().map(AttemptRow::into_attempt).collect()
    }

    async fn runtime_update_outcome(
        &self,
        id: Uuid,
    ) -> Result<Option<RuntimeUpdateResult>, PgComputerError> {
        let row = sqlx::query!(
            "SELECT outcome, refusal FROM agent_runtime_update WHERE id = $1",
            id,
        )
        .fetch_one(&self.pool)
        .await?;
        let Some(outcome) = row.outcome else {
            return Ok(None);
        };
        let outcome = outcome
            .parse()
            .map_err(|_| PgComputerError::Corrupt("invalid runtime update outcome".to_owned()))?;
        let refusal = row
            .refusal
            .map(|refusal| {
                refusal.parse().map_err(|_| {
                    PgComputerError::Corrupt("invalid runtime update refusal".to_owned())
                })
            })
            .transpose()?;
        Ok(Some(RuntimeUpdateResult { outcome, refusal }))
    }

    async fn claim_runtime_update(
        &self,
        holder: Uuid,
        lease: Duration,
        hosts: &[HostId],
    ) -> Result<Option<RuntimeUpdate>, PgComputerError> {
        let host_ids = host_ids(hosts);
        // One short transaction. First a due request, row-locked; a
        // rollout's only with its channel's rollout lock, which no pass then
        // holds (`PgReleaseChannels::lock_rollout`) and none takes until
        // this commits. The statement's snapshot predates that lock, so
        // whether the rollout still covers the update is read afresh after
        // it, and only then is the lease written. From the claim the update
        // counts as in flight, so no later pass moves the channel past it.
        let mut tx = self.pool.begin().await?;
        let Some(candidate) = sqlx::query!(
            r#"
            SELECT request.id, request.lease_holder IS NOT NULL AS "attempted!"
            FROM agent_runtime_update request
            JOIN hosted_runtime computer ON computer.id = request.computer_id
            WHERE request.outcome IS NULL AND request.lease_until <= now()
              AND computer.host_id = ANY($1)
              AND (request.channel IS NULL
                   OR pg_try_advisory_xact_lock(
                          hashtextextended('release-rollout:' || request.channel, 0)))
            ORDER BY request.lease_until, request.id LIMIT 1
            FOR UPDATE OF request SKIP LOCKED
            "#,
            &host_ids,
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };
        // A rollout's update whose channel paused or rolls another release
        // since it was queued, or whose computer is no longer on it (pinned
        // elsewhere, or unpinned from a channel that is not the default).
        let halted = sqlx::query_scalar!(
            r#"
            SELECT (request.channel IS NOT NULL AND NOT EXISTS (
                       SELECT 1 FROM release_channel channel
                       WHERE channel.channel = request.channel
                         AND channel.paused_at IS NULL
                         AND COALESCE(channel.candidate_runtime_version,
                                      channel.runtime_version) = request.release_version
                         AND (computer.runtime_channel = channel.channel
                              OR (computer.runtime_channel IS NULL AND channel.is_default))
                   )) AS "halted!"
            FROM agent_runtime_update request
            JOIN hosted_runtime computer ON computer.id = request.computer_id
            WHERE request.id = $1
            "#,
            candidate.id,
        )
        .fetch_one(&mut *tx)
        .await?;
        let row = sqlx::query!(
            r#"
            UPDATE agent_runtime_update
            SET lease_holder = $1, lease_until = now() + $2::bigint * interval '1 second'
            WHERE id = $3
            RETURNING id, computer_id, version, digest, source_url AS "source_url!",
                      deadline_at, channel, release_version, batch
            "#,
            holder,
            lease.num_seconds(),
            candidate.id,
        )
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(RuntimeUpdate {
            id: row.id,
            computer: ComputerId::new_from_uuid(row.computer_id),
            bundle: RuntimeBundle {
                version: row.version,
                digest: row.digest,
                url: row.source_url,
            },
            deadline: row.deadline_at,
            attempted: candidate.attempted,
            rollout: rollout_batch(row.channel, row.release_version, row.batch)?,
            halted,
        }))
    }

    async fn defer_runtime_update_settlement(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> Result<bool, PgComputerError> {
        let terminal = sqlx::query_scalar!(
            r#"
            UPDATE agent_runtime_update
            SET settle_failures = settle_failures + 1,
                lease_until = now() + interval '1 minute',
                outcome = CASE WHEN settle_failures >= 2 THEN 'needs_operator' END,
                finished_at = CASE WHEN settle_failures >= 2 THEN now() END,
                source_url = CASE WHEN settle_failures < 2 THEN source_url END
            WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
              AND deadline_at <= now()
            RETURNING (outcome = 'needs_operator') AS terminal
            "#,
            id,
            holder,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(terminal.flatten().unwrap_or(false))
    }

    async fn record_runtime_update_progress(
        &self,
        holder: Uuid,
        id: Uuid,
        progress: &RuntimeUpdateProgress,
        at: DateTime<Utc>,
    ) -> Result<bool, PgComputerError> {
        // A retried attempt fences and restarts again: its stamps replace
        // the earlier attempt's, so an online report pairs with this one.
        // The first reported source version stays: a retry after a finished
        // swap reads the target as the current selection.
        let updated = match progress {
            RuntimeUpdateProgress::Replacing { from: version } => sqlx::query!(
                r#"
                UPDATE agent_runtime_update SET from_version = COALESCE(from_version, $3)
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                version,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
            RuntimeUpdateProgress::Fenced {} => sqlx::query!(
                r#"
                UPDATE agent_runtime_update
                SET fenced_at = $3, restarted_at = NULL, back_online_at = NULL
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                at,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
            RuntimeUpdateProgress::Restarted {} => sqlx::query!(
                r#"
                UPDATE agent_runtime_update SET restarted_at = $3, back_online_at = NULL
                WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
                "#,
                id,
                holder,
                at,
            )
            .execute(&self.pool)
            .await?
            .rows_affected(),
        };
        Ok(updated == 1)
    }

    async fn runtime_update_back_online(
        &self,
        computer: ComputerId,
        at: DateTime<Utc>,
    ) -> Result<Option<RuntimeUpdateDowntime>, PgComputerError> {
        // Only the newest update counts: an older one the agent never
        // reported back from must not pair with a later, unrelated start.
        // Ids are UUIDv7, so the largest is the newest; a computer's update
        // history is a few rows, which `agent_runtime_update_computer` bounds.
        let row = sqlx::query!(
            r#"
            UPDATE agent_runtime_update item SET back_online_at = $2
            FROM (
                SELECT id FROM agent_runtime_update
                WHERE computer_id = $1 ORDER BY id DESC LIMIT 1
            ) newest
            WHERE item.id = newest.id AND item.restarted_at <= $2
              AND item.restarted_at > $3
              AND item.back_online_at IS NULL
            RETURNING item.id, item.version, item.from_version, item.outcome,
                      item.fenced_at, item.restarted_at AS "restarted_at!",
                      item.back_online_at AS "back_online_at!"
            "#,
            computer.as_uuid(),
            at,
            at - BACK_ONLINE_WINDOW,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let outcome = row
                .outcome
                .map(|outcome| {
                    outcome.parse().map_err(|_| {
                        PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
                    })
                })
                .transpose()?;
            Ok(RuntimeUpdateDowntime {
                id: row.id,
                to_version: row.version,
                from_version: row.from_version,
                outcome,
                fenced_at: row.fenced_at,
                restarted_at: row.restarted_at,
                back_online_at: row.back_online_at,
            })
        })
        .transpose()
    }

    async fn defer_runtime_update(&self, holder: Uuid, id: Uuid) -> Result<bool, PgComputerError> {
        let updated = sqlx::query!(
            r#"
            UPDATE agent_runtime_update
            SET outcome = 'refused', source_url = NULL, lease_holder = NULL,
                finished_at = now(), deferred_at = now()
            WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
            "#,
            id,
            holder,
        )
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    async fn finish_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
        result: RuntimeUpdateResult,
    ) -> Result<bool, PgComputerError> {
        let RuntimeUpdateResult { outcome, refusal } = result;
        let mut tx = self.pool.begin().await?;
        // The computer's row first, as starting an update takes it before
        // the one-unsettled-request index: the other order deadlocks with a
        // start for the same computer.
        let computer = sqlx::query_scalar!(
            r#"
            SELECT computer.id FROM hosted_runtime computer
            JOIN agent_runtime_update request ON request.computer_id = computer.id
            WHERE request.id = $1
            FOR UPDATE OF computer
            "#,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if computer.is_none() {
            return Ok(false);
        }
        let finished = sqlx::query!(
            r#"
            UPDATE agent_runtime_update
            SET outcome = $3, refusal = $4, source_url = NULL, lease_holder = NULL,
                finished_at = now()
            WHERE id = $1 AND lease_holder = $2 AND lease_until > now() AND outcome IS NULL
            RETURNING computer_id, release_version, version, digest
            "#,
            id,
            holder,
            outcome.as_ref(),
            refusal.map(<&str>::from),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(finished) = finished else {
            return Ok(false);
        };
        // What the computer runs changes with the outcome that changes it,
        // never later: an applied update records its bundle, and its release
        // when it was one (the CLI's bundle need not be); after a failed
        // rollback, what it runs is unknown. (One left for operator recovery
        // gets a new image, which clears it: `record_image`.)
        let runs = match outcome {
            RuntimeUpdateOutcome::Applied => Some((
                Some(finished.version),
                Some(finished.digest),
                finished.release_version,
            )),
            RuntimeUpdateOutcome::RollbackFailed => Some((None, None, None)),
            _ => None,
        };
        if let Some((bundle, digest, release)) = runs {
            sqlx::query!(
                r#"
                UPDATE hosted_runtime
                SET runtime_bundle = $2, runtime_digest = $3, runtime_version = $4
                WHERE id = $1
                "#,
                finished.computer_id,
                bundle,
                digest,
                release,
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(name = "computer.runtime_update.abandon_stored", skip_all, fields(update_id = %id), err)]
    async fn abandon_runtime_update(
        &self,
        id: Uuid,
    ) -> Result<RuntimeUpdateAbandoned, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        // The computer's row first, as finishing an update takes it: what
        // the computer runs may be forgotten below.
        let computer = sqlx::query_scalar!(
            r#"
            SELECT computer.id FROM hosted_runtime computer
            JOIN agent_runtime_update request ON request.computer_id = computer.id
            WHERE request.id = $1
            FOR UPDATE OF computer
            "#,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(computer) = computer else {
            return Ok(RuntimeUpdateAbandoned::NotFound);
        };
        // Under the request's lock, a lease holder's stamps and outcome
        // wait for this decision, and find the request settled after it.
        let Some(request) = sqlx::query!(
            r#"
            SELECT outcome, lease_holder IS NOT NULL AS "leased!",
                   (fenced_at IS NOT NULL OR restarted_at IS NOT NULL
                    OR back_online_at IS NOT NULL OR from_version IS NOT NULL) AS "started!"
            FROM agent_runtime_update WHERE id = $1
            FOR UPDATE
            "#,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(RuntimeUpdateAbandoned::NotFound);
        };
        if let Some(outcome) = request.outcome {
            let outcome: RuntimeUpdateOutcome = outcome.parse().map_err(|_| {
                PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
            })?;
            return Ok(match outcome {
                RuntimeUpdateOutcome::Abandoned => RuntimeUpdateAbandoned::Abandoned,
                outcome => RuntimeUpdateAbandoned::Settled(outcome),
            });
        }
        if request.started {
            return Ok(RuntimeUpdateAbandoned::Started);
        }
        sqlx::query!(
            r#"
            UPDATE agent_runtime_update
            SET outcome = 'abandoned', source_url = NULL, lease_holder = NULL,
                finished_at = now()
            WHERE id = $1
            "#,
            id,
        )
        .execute(&mut *tx)
        .await?;
        // A lease may have sent it to the guest, whose transaction could
        // still run after a lost connection: what the computer runs is
        // unknown until a later update says.
        if request.leased {
            sqlx::query!(
                r#"
                UPDATE hosted_runtime
                SET runtime_version = NULL, runtime_bundle = NULL, runtime_digest = NULL
                WHERE id = $1
                "#,
                computer,
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(RuntimeUpdateAbandoned::Abandoned)
    }

    #[tracing::instrument(name = "computer.runtime_update.clear_hold_stored", skip_all, fields(update_id = %id), err)]
    async fn clear_runtime_update_hold(
        &self,
        id: Uuid,
    ) -> Result<RuntimeUpdateHoldCleared, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        // The computer's row first, in the order every runtime update write
        // takes them, then the request's.
        let computer = sqlx::query_scalar!(
            r#"
            SELECT computer.id FROM hosted_runtime computer
            JOIN agent_runtime_update request ON request.computer_id = computer.id
            WHERE request.id = $1
            FOR UPDATE OF computer
            "#,
            id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if computer.is_none() {
            return Ok(RuntimeUpdateHoldCleared::NotFound);
        }
        let Some(request) = sqlx::query!(
            "SELECT outcome FROM agent_runtime_update WHERE id = $1 FOR UPDATE",
            id,
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(RuntimeUpdateHoldCleared::NotFound);
        };
        let outcome = request
            .outcome
            .map(|outcome| {
                outcome.parse::<RuntimeUpdateOutcome>().map_err(|_| {
                    PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
                })
            })
            .transpose()?;
        if outcome != Some(RuntimeUpdateOutcome::NeedsOperator) {
            return Ok(RuntimeUpdateHoldCleared::NotHeld(outcome));
        }
        // A hold cleared before keeps when it was cleared.
        sqlx::query!(
            "UPDATE agent_runtime_update SET cleared_at = now() WHERE id = $1 AND cleared_at IS NULL",
            id,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(RuntimeUpdateHoldCleared::Cleared)
    }

    async fn forget_runtime_version(
        &self,
        holder: Uuid,
        id: Uuid,
    ) -> Result<bool, PgComputerError> {
        let forgotten = sqlx::query!(
            r#"
            UPDATE hosted_runtime computer
            SET runtime_version = NULL, runtime_bundle = NULL, runtime_digest = NULL
            FROM agent_runtime_update request
            WHERE request.id = $1 AND request.lease_holder = $2 AND request.lease_until > now()
              AND request.outcome IS NULL AND computer.id = request.computer_id
            "#,
            id,
            holder,
        )
        .execute(&self.pool)
        .await?;
        Ok(forgotten.rows_affected() == 1)
    }
}

struct AttemptRow {
    id: Uuid,
    computer_id: Uuid,
    batch: i16,
    outcome: Option<String>,
    finished_at: Option<DateTime<Utc>>,
    fenced_at: Option<DateTime<Utc>>,
    back_online_at: Option<DateTime<Utc>>,
    deferred: bool,
    superseded: bool,
    before_image: bool,
}

impl AttemptRow {
    fn into_attempt(self) -> Result<RolloutAttempt, PgComputerError> {
        Ok(RolloutAttempt {
            id: self.id,
            computer: ComputerId::new_from_uuid(self.computer_id),
            batch: u8::try_from(self.batch)
                .map_err(|_| PgComputerError::Corrupt("invalid runtime update batch".to_owned()))?,
            outcome: self
                .outcome
                .map(|outcome| {
                    outcome.parse().map_err(|_| {
                        PgComputerError::Corrupt("invalid runtime update outcome".to_owned())
                    })
                })
                .transpose()?,
            finished_at: self.finished_at,
            fenced_at: self.fenced_at,
            back_online_at: self.back_online_at,
            deferred: self.deferred,
            superseded: self.superseded,
            before_image: self.before_image,
        })
    }
}

impl hosted_runtimes_core::computer_admin::ComputerRuntimeVersions for PgComputerRepo {
    type Err = PgComputerError;

    async fn running_runtime(
        &self,
        computer: ComputerId,
    ) -> Result<Option<hosted_runtimes_core::runtime_update::RunningRuntime>, PgComputerError> {
        let Some(row) = sqlx::query!(
            "SELECT runtime_bundle, runtime_digest, runtime_version FROM hosted_runtime WHERE id = $1",
            computer.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        super::running_runtime(row.runtime_bundle, row.runtime_digest, row.runtime_version)
    }
}
