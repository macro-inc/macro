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
            "SELECT recording_enabled, participant_notice FROM call_recording_settings WHERE user_id = $1",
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
            INSERT INTO call_recording_settings (user_id, recording_enabled, participant_notice)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id) DO UPDATE
            SET recording_enabled = EXCLUDED.recording_enabled,
                participant_notice = EXCLUDED.participant_notice,
                updated_at = now()
            "#,
            user_id,
            settings.recording_enabled,
            settings.participant_notice,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    pub(super) async fn read_call_recording(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallRecordingSettings>, sqlx::Error> {
        sqlx::query_as!(
            CallRecordingSettings,
            "SELECT recording_enabled, participant_notice FROM calls WHERE id = $1",
            call_id,
        )
        .fetch_optional(&self.pool)
        .await
    }
}
