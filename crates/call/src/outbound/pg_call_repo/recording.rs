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
            "SELECT recording_enabled, require_consent, recording_stopped_at FROM calls WHERE id = $1",
            call_id,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| CallRecordingState {
            settings: CallRecordingSettings {
                recording_enabled: row.recording_enabled,
                require_consent: row.require_consent,
            },
            stopped_at: row.recording_stopped_at,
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
        sqlx::query_as!(
            StoppedCallRecording,
            r#"
            UPDATE calls
               SET recording_stopped_at = COALESCE(recording_stopped_at, now())
             WHERE id = $1
            RETURNING recording_stopped_at AS "stopped_at!", egress_id
            "#,
            call_id,
        )
        .fetch_optional(&self.pool)
        .await
    }
}
