//! Owners' recording choices and the choices each active call started with.

#[cfg(test)]
mod test;

use super::*;

impl PgCallRepo {
    #[tracing::instrument(err, skip_all)]
    pub(super) async fn read_recording_settings(
        &self,
        user_id: &str,
    ) -> Result<CallRecordingSettings, sqlx::Error> {
        let row = sqlx::query_as!(
            CallRecordingSettings,
            "SELECT recording_enabled, require_consent FROM call_recording_settings WHERE user_id = $1",
            user_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.unwrap_or_default())
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn write_recording_settings(
        &self,
        user_id: &str,
        settings: CallRecordingSettings,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            INSERT INTO call_recording_settings (user_id, recording_enabled, require_consent)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id) DO UPDATE
            SET recording_enabled = EXCLUDED.recording_enabled,
                require_consent = EXCLUDED.require_consent,
                updated_at = now()
            "#,
            user_id,
            settings.recording_enabled,
            settings.require_consent,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn read_call_recording(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallRecordingState>, sqlx::Error> {
        let row = sqlx::query!(
            r#"
            SELECT recording_enabled, require_consent, recording_stopped_at, recording_discarded_at
              FROM calls
             WHERE id = $1
            "#,
            call_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let periods = sqlx::query_as!(
            RecordingPeriod,
            r#"
            SELECT started_at, stopped_at
              FROM call_recording_parts
             WHERE call_id = $1
             ORDER BY part_index
            "#,
            call_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(Some(CallRecordingState {
            settings: CallRecordingSettings {
                recording_enabled: row.recording_enabled,
                require_consent: row.require_consent,
            },
            stopped_at: row.recording_stopped_at,
            discarded_at: row.recording_discarded_at,
            periods,
        }))
    }

    /// Takes the call's row lock, like archival and recorder attachment: a
    /// recorder attached before this is returned to be stopped, and one
    /// attached after it is refused.
    #[tracing::instrument(err, skip(self))]
    pub(super) async fn write_recording_stopped(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<StoppedCallRecording>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let Some(call) = lock_call_recording(&mut tx, call_id).await? else {
            return Ok(None);
        };
        let stopped = stop_locked(&mut tx, call_id, &call).await?;
        tx.commit().await?;
        Ok(Some(stopped))
    }

    /// Stops the recording like [`Self::write_recording_stopped`] and, under
    /// the same row lock, discards everything the live session recorded
    /// before now: the parts that started with it or after (at or after the
    /// session's `calls.created_at`); one discarded earlier keeps its time
    /// and who discarded it. An earlier session of a resumed meeting is an
    /// ended record others may have seen: its parts, record columns,
    /// transcript, voices and summary stay. Transcript ingest takes the
    /// call's row lock too (`FOR KEY SHARE`), so a segment written while this
    /// ran is committed before the deletes below read, and one written after
    /// sees the discard and deletes the voice it brought. The parts keep
    /// their files' keys, pending, until their delete is recorded
    /// (`write_discarded_files_deleted`).
    #[tracing::instrument(err, skip(self, actor))]
    pub(super) async fn write_recording_discarded(
        &self,
        call_id: &Uuid,
        actor: &str,
    ) -> Result<Option<DiscardedCallRecording>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let Some(call) = lock_call_recording(&mut tx, call_id).await? else {
            return Ok(None);
        };
        let stopped = stop_locked(&mut tx, call_id, &call).await?;

        // Discarded already when the last change was a discard: it stopped
        // the recording, and nothing resumed it since.
        let earlier_discard = call.recording_discarded_at.filter(|discarded_at| {
            call.recording_stopped_at
                .is_some_and(|stopped_at| *discarded_at >= stopped_at)
        });
        // The call's own recorder, file and preview are part 0's, which is
        // discarded below; forget them so archival carries none of them.
        let discarded = sqlx::query!(
            r#"
            UPDATE calls
               SET recording_discarded_at = COALESCE($2, clock_timestamp()),
                   recording_discarded_by = CASE WHEN $2::timestamptz IS NULL
                                                 THEN $3
                                                 ELSE COALESCE(recording_discarded_by, $3) END,
                   egress_id = NULL,
                   recording_key = NULL,
                   preview_url = NULL,
                   recording_started_at = NULL
             WHERE id = $1
            RETURNING recording_discarded_at AS "discarded_at!",
                      recording_discarded_by AS "discarded_by!"
            "#,
            call_id,
            earlier_discard,
            actor,
        )
        .fetch_one(tx.as_mut())
        .await?;
        let discarded_at = discarded.discarded_at;
        // The session's first part (part 0, or the part a resumed meeting's
        // session opened) takes the call's file and preview when it lacks
        // them, so a retry still finds them once the call forgot them.
        let parts = sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET discarded_at = COALESCE(discarded_at, $2),
                   recording_key = CASE WHEN started_at = $5
                                        THEN COALESCE(recording_key, $3)
                                        ELSE recording_key END,
                   preview_key = CASE WHEN started_at = $5
                                      THEN COALESCE(preview_key, $4)
                                      ELSE preview_key END
             WHERE call_id = $1 AND started_at >= $5
            RETURNING part_index, recording_key, preview_key, files_deleted_at
            "#,
            call_id,
            discarded_at,
            call.recording_key,
            call.preview_url,
            call.created_at,
        )
        .fetch_all(tx.as_mut())
        .await?;
        let transcript = sqlx::query!("DELETE FROM call_transcripts WHERE call_id = $1", call_id,)
            .execute(tx.as_mut())
            .await?;
        // The voices transcript ingest made from this session's speech: their
        // embeddings are the discarded audio's. Another call that matched one
        // since keeps its lines, without the voice (`ON DELETE SET NULL`), and
        // makes a new one from its own speech; a user linked to one loses
        // the link (`ON DELETE CASCADE`), and is enrolled again from a call
        // that keeps its transcript.
        let voices = sqlx::query!(
            "DELETE FROM voice WHERE source_call_id = $1 AND source_spoken_at >= $2",
            call_id,
            call.created_at,
        )
        .execute(tx.as_mut())
        .await?;
        let discarded_by_macro_user_id = sqlx::query_scalar!(
            r#"SELECT macro_user_id AS "macro_user_id?: Uuid" FROM "User" WHERE id = $1"#,
            discarded.discarded_by,
        )
        .fetch_optional(tx.as_mut())
        .await?
        .flatten();
        tx.commit().await?;

        let part_count = parts.len();
        let mut files: Vec<DiscardedPartFiles> = parts
            .into_iter()
            .filter(|part| part.files_deleted_at.is_none())
            .map(|part| DiscardedPartFiles {
                call_id: *call_id,
                part_index: part.part_index,
                recording_key: part.recording_key,
                preview_key: part.preview_key,
            })
            .collect();
        files.sort_by_key(|part| part.part_index);
        Ok(Some(DiscardedCallRecording {
            stopped,
            discarded_at,
            newly_discarded: earlier_discard.is_none(),
            parts: part_count,
            transcript_segments: transcript.rows_affected(),
            voices: voices.rows_affected(),
            discarded_by: discarded.discarded_by,
            discarded_by_macro_user_id,
            files,
        }))
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn read_discarded_files(
        &self,
        limit: i64,
    ) -> Result<Vec<DiscardedPartFiles>, sqlx::Error> {
        // Each sweep takes the stretches it tried longest ago (or never),
        // and marks them tried, so files whose delete keeps failing go to the
        // back. Another instance sweeping meanwhile skips the ones taken here.
        sqlx::query_as!(
            DiscardedPartFiles,
            r#"
            WITH taken AS (
                SELECT call_id, part_index
                  FROM call_recording_parts
                 WHERE discarded_at IS NOT NULL AND files_deleted_at IS NULL
                 ORDER BY files_attempted_at NULLS FIRST, discarded_at
                 LIMIT $1
                   FOR UPDATE SKIP LOCKED
            )
            UPDATE call_recording_parts p
               SET files_attempted_at = clock_timestamp()
              FROM taken
             WHERE p.call_id = taken.call_id AND p.part_index = taken.part_index
            RETURNING p.call_id, p.part_index, p.recording_key, p.preview_key
            "#,
            limit,
        )
        .fetch_all(&self.pool)
        .await
        .map(|mut taken| {
            taken.sort_by_key(|part| (part.call_id, part.part_index));
            taken
        })
    }

    /// Only while the part still names the files that were deleted: one
    /// stored since keeps it pending.
    #[tracing::instrument(err, skip_all, fields(call.id = %files.call_id, part = files.part_index))]
    pub(super) async fn write_discarded_files_deleted(
        &self,
        files: &DiscardedPartFiles,
    ) -> Result<bool, sqlx::Error> {
        let marked = sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET files_deleted_at = clock_timestamp()
             WHERE call_id = $1
               AND part_index = $2
               AND discarded_at IS NOT NULL
               AND recording_key IS NOT DISTINCT FROM $3
               AND preview_key IS NOT DISTINCT FROM $4
            "#,
            files.call_id,
            files.part_index,
            files.recording_key,
            files.preview_key,
        )
        .execute(&self.pool)
        .await?;
        Ok(marked.rows_affected() > 0)
    }

    /// Takes the call's row lock like a stop. A call stopped before parts
    /// were kept (none stored) gets its part 0 here, ending at that stop.
    #[tracing::instrument(err, skip(self))]
    pub(super) async fn write_recording_resumed(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<ResumedCallRecording>, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let Some(call) = sqlx::query!(
            r#"
            SELECT created_at, egress_id, recording_key, recording_started_at, recording_stopped_at
              FROM calls
             WHERE id = $1
               FOR UPDATE
            "#,
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await?
        else {
            return Ok(None);
        };
        let last = sqlx::query_as!(
            RecordingPartStarted,
            r#"
            SELECT part_index, started_at, egress_id
              FROM call_recording_parts
             WHERE call_id = $1
             ORDER BY part_index DESC
             LIMIT 1
            "#,
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await?;

        let Some(stopped_at) = call.recording_stopped_at else {
            tx.commit().await?;
            return Ok(Some(match last {
                Some(part) => ResumedCallRecording::AlreadyRecording(part),
                None => ResumedCallRecording::NeverStopped,
            }));
        };

        let part_index = match last {
            Some(part) => part.part_index.checked_add(1).ok_or_else(|| {
                sqlx::Error::Protocol("the call has as many recording parts as it can".into())
            })?,
            None => {
                sqlx::query!(
                    r#"
                    INSERT INTO call_recording_parts
                        (call_id, part_index, started_at, stopped_at, egress_id, recording_key, recording_started_at)
                    VALUES ($1, 0, $2, $3, $4, $5, $6)
                    "#,
                    call_id,
                    call.created_at,
                    stopped_at,
                    call.egress_id,
                    call.recording_key,
                    call.recording_started_at,
                )
                .execute(tx.as_mut())
                .await?;
                1
            }
        };
        let started_at = sqlx::query_scalar!(
            r#"
            UPDATE calls
               SET recording_stopped_at = NULL
             WHERE id = $1
            RETURNING clock_timestamp() AS "started_at!"
            "#,
            call_id,
        )
        .fetch_one(tx.as_mut())
        .await?;
        sqlx::query!(
            r#"
            INSERT INTO call_recording_parts (call_id, part_index, started_at)
            VALUES ($1, $2, $3)
            "#,
            call_id,
            part_index,
            started_at,
        )
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        Ok(Some(ResumedCallRecording::Resumed(RecordingPartStarted {
            part_index,
            started_at,
            egress_id: None,
        })))
    }

    /// A stop ends the part under the part's row lock, so the recorder is
    /// either attached first and returned to the stop, or refused.
    #[tracing::instrument(err, skip(self))]
    pub(super) async fn write_recording_part_egress(
        &self,
        call_id: &Uuid,
        part_index: i16,
        egress_id: &str,
    ) -> Result<bool, sqlx::Error> {
        let attached = sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET egress_id = $3
             WHERE call_id = $1
               AND part_index = $2
               AND stopped_at IS NULL
               AND (egress_id IS NULL OR egress_id = $3)
            "#,
            call_id,
            part_index,
            egress_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(attached.rows_affected() > 0)
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn claim_recording_change(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
        sqlx::query_scalar!(
            r#"
            UPDATE calls
               SET recording_change_until = clock_timestamp() + make_interval(secs => $2)
             WHERE id = $1
               AND (recording_change_until IS NULL OR recording_change_until < clock_timestamp())
            RETURNING recording_change_until AS "until!"
            "#,
            call_id,
            RECORDING_CHANGE_LEASE.as_secs_f64(),
        )
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn release_recording_change(
        &self,
        call_id: &Uuid,
        until: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE calls
               SET recording_change_until = NULL
             WHERE id = $1 AND recording_change_until = $2
            "#,
            call_id,
            until,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn write_recording_part_key(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> Result<Option<RecordingPartFile>, sqlx::Error> {
        // A discarded part's file is pending deletion again.
        let part = sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET recording_key = $2,
                   files_deleted_at = NULL
             WHERE egress_id = $1
            RETURNING call_id, part_index, preview_key, discarded_at IS NOT NULL AS "discarded!"
            "#,
            egress_id,
            recording_key,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(part) = part else {
            return Ok(None);
        };
        // A resumed meeting has its record while it is live again: archived
        // only once no session is live.
        let archived = sqlx::query!(
            r#"
            SELECT channel_id FROM call_records
             WHERE id = $1
               AND NOT EXISTS (SELECT 1 FROM calls WHERE id = $1)
            "#,
            part.call_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(Some(RecordingPartFile {
            call_id: part.call_id,
            discarded: part.discarded.then(|| DiscardedPartFiles {
                call_id: part.call_id,
                part_index: part.part_index,
                recording_key: Some(recording_key.to_string()),
                preview_key: part.preview_key,
            }),
            archived: archived.is_some(),
            channel_id: archived.and_then(|record| record.channel_id),
        }))
    }
}

/// How long a stop or resume holds a call's recording at most: long enough
/// for LiveKit's calls, short enough that one that crashed frees it soon.
const RECORDING_CHANGE_LEASE: std::time::Duration = std::time::Duration::from_secs(30);

/// What a stop or discard reads of a call under its row lock.
struct LockedCall {
    created_at: DateTime<Utc>,
    egress_id: Option<String>,
    recording_key: Option<String>,
    preview_url: Option<String>,
    recording_started_at: Option<DateTime<Utc>>,
    recording_stopped_at: Option<DateTime<Utc>>,
    recording_discarded_at: Option<DateTime<Utc>>,
}

/// Lock an active call's row for a stop or discard; `None` when no active
/// call has this id.
async fn lock_call_recording(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    call_id: &Uuid,
) -> Result<Option<LockedCall>, sqlx::Error> {
    sqlx::query_as!(
        LockedCall,
        r#"
        SELECT created_at, egress_id, recording_key, preview_url, recording_started_at,
               recording_stopped_at, recording_discarded_at
          FROM calls
         WHERE id = $1
           FOR UPDATE
        "#,
        call_id,
    )
    .fetch_optional(tx.as_mut())
    .await
}

/// Mark the locked call's recording stopped. The first stop stores the
/// stretch from the call's start, with what the call's row knows of its
/// recorder, as part 0; a later one ends the part a resume started. One
/// already stopped answers with that stop and its stretch's recorder, so
/// the caller stops it again.
async fn stop_locked(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    call_id: &Uuid,
    call: &LockedCall,
) -> Result<StoppedCallRecording, sqlx::Error> {
    if let Some(stopped_at) = call.recording_stopped_at {
        let egress_id = sqlx::query_scalar!(
            r#"
            SELECT egress_id
              FROM call_recording_parts
             WHERE call_id = $1
             ORDER BY part_index DESC
             LIMIT 1
            "#,
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await?
        .flatten();
        return Ok(StoppedCallRecording {
            stopped_at,
            egress_id: egress_id.or_else(|| call.egress_id.clone()),
        });
    }

    // The clock after the lock, so a stop never precedes the resume it ends.
    let stopped_at = sqlx::query_scalar!(
        r#"
        UPDATE calls
           SET recording_stopped_at = clock_timestamp()
         WHERE id = $1
        RETURNING recording_stopped_at AS "stopped_at!"
        "#,
        call_id,
    )
    .fetch_one(tx.as_mut())
    .await?;
    let resumed_part = sqlx::query_scalar!(
        r#"
        UPDATE call_recording_parts
           SET stopped_at = $2
         WHERE call_id = $1 AND stopped_at IS NULL
        RETURNING egress_id
        "#,
        call_id,
        stopped_at,
    )
    .fetch_optional(tx.as_mut())
    .await?;
    let egress_id = match resumed_part {
        Some(egress_id) => egress_id,
        None => {
            sqlx::query!(
                r#"
                INSERT INTO call_recording_parts
                    (call_id, part_index, started_at, stopped_at, egress_id, recording_key, recording_started_at)
                VALUES ($1, 0, $2, $3, $4, $5, $6)
                ON CONFLICT (call_id, part_index) DO NOTHING
                "#,
                call_id,
                call.created_at,
                stopped_at,
                call.egress_id,
                call.recording_key,
                call.recording_started_at,
            )
            .execute(tx.as_mut())
            .await?;
            call.egress_id.clone()
        }
    };
    Ok(StoppedCallRecording {
        stopped_at,
        egress_id,
    })
}

/// A call's recorded stretches, in order; empty for a call never stopped.
/// Discarded stretches are left out: nothing of them is kept.
pub(super) async fn read_recording_parts(
    executor: impl sqlx::PgExecutor<'_>,
    call_id: &Uuid,
) -> Result<Vec<CallRecordingPart>, sqlx::Error> {
    sqlx::query_as!(
        CallRecordingPart,
        r#"
        SELECT part_index AS index, started_at, stopped_at, recording_started_at,
               recording_key, NULL::text AS recording_url
          FROM call_recording_parts
         WHERE call_id = $1 AND discarded_at IS NULL
         ORDER BY part_index
        "#,
        call_id,
    )
    .fetch_all(executor)
    .await
}
