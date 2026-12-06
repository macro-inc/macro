//! Atomic call archival and participant coordination.

use super::*;

impl PgCallRepo {
    #[tracing::instrument(err, skip(self), fields(call.sessions = tracing::field::Empty))]
    pub(super) async fn archive_session(
        &self,
        call_id: &Uuid,
        room_name: &str,
        require_empty: bool,
        program_only_before: Option<DateTime<Utc>>,
    ) -> Result<Option<ArchivedCall>, CallError> {
        let (admitted_channel, _permit) = admit_channel_write(&self.pool, call_id)
            .await
            .map_err(super::map_database_error)?;
        let mut tx = self.pool.begin().await.map_err(super::map_database_error)?;
        // The live share-with-team intent is translated into canonical team
        // sharing below, so take the shared guard before moving any rows.
        share_permission_db_utils::team_share::acquire_guard(&mut tx)
            .await
            .map_err(super::map_database_error)?;

        // Fetch and lock the live session so concurrent archive_call callers
        // serialize. The room names the session: a caller still holding an
        // earlier session of a resumed meeting finds nothing to archive.
        let call = sqlx::query!(
            r#"
            SELECT id, channel_id, room_name, created_by, created_at, egress_id, recording_key, preview_url, recording_started_at, recording_enabled, recording_stopped_at, share_permission_id, share_with_team, meeting_id,
                   (SELECT title FROM call_meetings WHERE id = calls.meeting_id) AS meeting_title
            FROM calls
            WHERE id = $1 AND room_name = $2
            FOR UPDATE
            "#,
            call_id,
            room_name,
        )
        .fetch_optional(tx.as_mut())
        .await.map_err(super::map_database_error)?
        .ok_or_else(|| CallError::NotFound(call_id.to_string()))?;

        if require_empty
            && sqlx::query_scalar!(
                r#"SELECT (
                    EXISTS(SELECT 1 FROM call_participants WHERE call_id = $1 AND left_at IS NULL)
                    OR EXISTS(SELECT 1 FROM call_guests WHERE call_id = $1 AND left_at IS NULL)
                ) AS "exists!""#,
                call_id,
            )
            .fetch_one(tx.as_mut())
            .await
            .map_err(super::map_database_error)?
        {
            return Ok(None);
        }

        if let Some(before) = program_only_before {
            let eligible = sqlx::query_scalar!(
                r#"SELECT (
                    EXISTS (SELECT 1 FROM call_participants WHERE call_id = $1 AND left_at IS NULL AND client <> 'person')
                    AND NOT EXISTS (SELECT 1 FROM call_participants WHERE call_id = $1 AND left_at IS NULL AND client = 'person')
                    AND NOT EXISTS (SELECT 1 FROM call_guests WHERE call_id = $1 AND left_at IS NULL)
                    AND COALESCE((SELECT MAX(left_at) FROM call_participants WHERE call_id = $1 AND client = 'person'), $2) <= $3
                    AND COALESCE((SELECT MAX(left_at) FROM call_guests WHERE call_id = $1), $2) <= $3
                ) AS "eligible!""#,
                call_id,
                call.created_at,
                before,
            )
            .fetch_one(tx.as_mut())
            .await.map_err(super::map_database_error)?;
            if !eligible {
                return Ok(None);
            }
        }

        let ended_at = Utc::now().trunc_subsecs(6);
        let duration_ms = ended_at
            .signed_duration_since(call.created_at)
            .num_milliseconds()
            .max(0);
        let recording_ready = call.recording_key.is_some();
        // A live Macro call enters team memory at archive only when it has a
        // channel: standalone invitations and their records keep team sharing
        // off. (Imports never pass through here; their owner shares them.)
        let share_with_team = call.channel_id.is_some() && call.share_with_team;

        // A record with this id means the session is a resumed meeting's
        // later session: merge it into that record instead of inserting one.
        let existing = sqlx::query!(
            "SELECT started_at FROM call_records WHERE id = $1 FOR UPDATE",
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;
        let (started_at, ended_at, duration_ms, sessions) = match existing {
            None => {
                // Insert into call_records (including egress_id and any early
                // recording keys). The record keeps the same id as the
                // original call. The legacy column is still copied for older
                // readers until it is dropped; new readers derive
                // `share_with_team` from canonical state.
                sqlx::query!(
                    r#"
                    INSERT INTO call_records (id, channel_id, room_name, created_by, started_at, ended_at, duration_ms, egress_id, recording_key, preview_url, recording_started_at, share_permission_id, share_with_team, meeting_id, custom_name, recording_enabled, recording_stopped_at)
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
                    "#,
                    call_id,
                    call.channel_id,
                    call.room_name,
                    call.created_by,
                    call.created_at,
                    ended_at,
                    duration_ms,
                    call.egress_id,
                    call.recording_key,
                    call.preview_url,
                    call.recording_started_at,
                    &call.share_permission_id,
                    share_with_team,
                    call.meeting_id,
                    call.meeting_title,
                    call.recording_enabled,
                    call.recording_stopped_at,
                )
                .execute(tx.as_mut())
                .await.map_err(super::map_database_error)?;
                (call.created_at, ended_at, duration_ms, 1)
            }
            Some(existing) => {
                // The service and database clocks can disagree; a session
                // never ends before it started.
                let session_ended_at = ended_at.max(call.created_at);
                sqlx::query!(
                    r#"
                    INSERT INTO call_record_sessions (room_name, call_record_id, started_at, ended_at)
                    VALUES ($1, $2, $3, $4)
                    "#,
                    call.room_name,
                    call_id,
                    call.created_at,
                    session_ended_at,
                )
                .execute(tx.as_mut())
                .await.map_err(super::map_database_error)?;
                // The record's own columns keep describing the first session,
                // whose recording is part 0; this session recorded into the
                // parts its resume opened. Only the whole call's end, talk
                // time and where its recording stopped move.
                let merged = sqlx::query!(
                    r#"
                    UPDATE call_records
                       SET ended_at = GREATEST(ended_at, $2),
                           duration_ms = duration_ms + $3,
                           recording_stopped_at = $4
                     WHERE id = $1
                    RETURNING ended_at, duration_ms,
                              (SELECT COUNT(*) FROM call_record_sessions WHERE call_record_id = $1) AS "later_sessions!"
                    "#,
                    call_id,
                    session_ended_at,
                    duration_ms,
                    call.recording_stopped_at,
                )
                .fetch_one(tx.as_mut())
                .await.map_err(super::map_database_error)?;
                (
                    existing.started_at,
                    merged.ended_at,
                    merged.duration_ms,
                    merged.later_sessions + 1,
                )
            }
        };
        tracing::Span::current().record("call.sessions", sessions);

        // A part a resume started records until the session ends. The part
        // keeps the call's id, so it needs no copy to stay with the record.
        sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET stopped_at = GREATEST(started_at, $2)
             WHERE call_id = $1 AND stopped_at IS NULL
            "#,
            call_id,
            ended_at,
        )
        .execute(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;

        // Translate the live intent into canonical team sharing: View for the
        // creator's current team when the toggle was on, nothing otherwise.
        team_share::translate_live_share_with_team(&mut tx, call_id, share_with_team).await?;

        // Copy all lifetime-distinct participants (including soft-deleted) to
        // call_record_participants, one row per user. A user who was in an
        // earlier session keeps their first join and takes this session's
        // leave.
        sqlx::query!(
            r#"
            INSERT INTO call_record_participants (call_record_id, user_id, joined_at, left_at)
            SELECT $1, user_id, joined_at, left_at
            FROM call_participants
            WHERE call_id = $1
            ON CONFLICT (call_record_id, user_id) DO UPDATE SET left_at = EXCLUDED.left_at
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;
        let participants = sqlx::query_scalar!(
            "SELECT user_id FROM call_record_participants WHERE call_record_id = $1",
            call_id,
        )
        .fetch_all(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;

        // Copy guests the same way; the archived rows keep the guest ids so
        // transcript speaker ids remain resolvable to display names. Guest ids
        // are minted per join, so an earlier session's guests never conflict.
        sqlx::query!(
            r#"
            INSERT INTO call_record_guests (call_record_id, id, display_name, joined_at, left_at)
            SELECT $1, id, display_name, joined_at, left_at
            FROM call_guests
            WHERE call_id = $1
            ON CONFLICT (call_record_id, id) DO NOTHING
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;

        // Copy transcripts to call_record_transcripts, rolling up consecutive
        // segments that share both speaker_id and diarized_speaker_id when the
        // gap between them (next.started_at - prev.ended_at) is <= 5 seconds.
        // voice_id must also match so the propagated value is unambiguous.
        // A later session's lines number on from the earlier sessions', so
        // `sequence_num` keeps following time across the whole call.
        sqlx::query!(
            r#"
            WITH ordered AS (
                SELECT
                    segment_id,
                    speaker_id,
                    diarized_speaker_id,
                    voice_id,
                    content,
                    started_at,
                    ended_at,
                    sequence_num,
                    LAG(speaker_id) OVER w AS prev_speaker_id,
                    LAG(diarized_speaker_id) OVER w AS prev_diarized_speaker_id,
                    LAG(voice_id) OVER w AS prev_voice_id,
                    LAG(ended_at) OVER w AS prev_ended_at
                FROM call_transcripts
                WHERE call_id = $1
                WINDOW w AS (ORDER BY sequence_num)
            ),
            marked AS (
                SELECT
                    segment_id,
                    speaker_id,
                    diarized_speaker_id,
                    voice_id,
                    content,
                    started_at,
                    ended_at,
                    sequence_num,
                    CASE
                        WHEN prev_speaker_id IS NOT NULL
                            AND speaker_id = prev_speaker_id
                            AND diarized_speaker_id IS NOT DISTINCT FROM prev_diarized_speaker_id
                            AND voice_id IS NOT DISTINCT FROM prev_voice_id
                            AND prev_ended_at IS NOT NULL
                            AND started_at - prev_ended_at <= INTERVAL '5 seconds'
                        THEN 0
                        ELSE 1
                    END AS is_new_group
                FROM ordered
            ),
            grouped AS (
                SELECT
                    segment_id,
                    speaker_id,
                    diarized_speaker_id,
                    voice_id,
                    content,
                    started_at,
                    ended_at,
                    sequence_num,
                    SUM(is_new_group) OVER (ORDER BY sequence_num) AS group_id
                FROM marked
            ),
            earlier AS (
                SELECT COALESCE(MAX(sequence_num), 0) AS last_sequence_num
                FROM call_record_transcripts
                WHERE call_record_id = $1
            )
            INSERT INTO call_record_transcripts (call_record_id, segment_id, speaker_id, diarized_speaker_id, voice_id, content, started_at, ended_at, sequence_num)
            SELECT
                $1,
                MIN(segment_id),
                MIN(speaker_id),
                MIN(diarized_speaker_id),
                -- voice_id is UUID (no MIN); all rows in a group share the same value via IS NOT DISTINCT FROM.
                (array_agg(voice_id ORDER BY sequence_num))[1],
                STRING_AGG(content, ' ' ORDER BY sequence_num),
                MIN(started_at),
                MAX(ended_at),
                MIN(sequence_num) + (SELECT last_sequence_num FROM earlier)
            FROM grouped
            GROUP BY group_id
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await.map_err(super::map_database_error)?;

        let channel_thread = sqlx::query_scalar!(
            r#"SELECT discussion = 'channel_thread' AS "channel_thread!" FROM call_entities WHERE id = $1"#,
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await.map_err(super::map_database_error)?
        .unwrap_or(false);
        let channel_id = if channel_thread {
            call.channel_id
        } else {
            None
        };
        check_admitted_channel(admitted_channel, channel_id).map_err(super::map_database_error)?;

        // Delete the ephemeral call (cascades to call_participants and call_transcripts).
        sqlx::query!(
            r#"
            DELETE FROM calls WHERE id = $1
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(super::map_database_error)?;

        let archived = ArchivedCall {
            call_id: call.id,
            channel_id: call.channel_id,
            created_by: call.created_by,
            started_at,
            ended_at,
            duration_ms,
            egress_id: call.egress_id,
            recording_ready,
            participants,
            channel_thread,
        };

        if channel_thread && let Some(channel_id) = archived.channel_id {
            channel_change_db_utils::append_in(
                &mut tx,
                channel_id,
                channel_change_db_utils::Change::Message(*call_id),
            )
            .await
            .map_err(super::map_database_error)?;
        }
        tx.commit().await.map_err(super::map_database_error)?;
        Ok(Some(archived))
    }
}

/// Capture the call-owned discussion identity before deletion triggers remove it.
pub(super) async fn channel_thread_in<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    call_id: &Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT channel_id AS "channel_id!" FROM call_entities
           WHERE id = $1 AND discussion = 'channel_thread' AND channel_id IS NOT NULL"#,
        call_id,
    )
    .fetch_optional(executor)
    .await
}

/// Discover the channel without retaining a connection while admission waits.
pub(super) async fn admit_channel_write(
    pool: &sqlx::PgPool,
    call_id: &Uuid,
) -> Result<(Option<Uuid>, Option<message_write_gate::WritePermit>), sqlx::Error> {
    let channel_id = channel_thread_in(pool, call_id).await?;
    let permit = if let Some(channel_id) = channel_id {
        Some(
            message_write_gate::acquire("channel", &channel_id.to_string())
                .await
                .map_err(|error| {
                    sqlx::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, error))
                })?,
        )
    } else {
        None
    };
    Ok((channel_id, permit))
}

/// A discovery race must retry without writing under another channel's permit.
pub(super) fn check_admitted_channel(
    admitted: Option<Uuid>,
    current: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    if admitted != current {
        return Err(sqlx::Error::Protocol(
            "call discussion changed before write admission".to_owned(),
        ));
    }
    Ok(())
}

pub(super) async fn lock_active_call(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    call_id: &Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query_scalar!("SELECT id FROM calls WHERE id = $1 FOR KEY SHARE", call_id)
        .fetch_one(tx.as_mut())
        .await?;
    Ok(())
}

#[cfg(test)]
mod test;
