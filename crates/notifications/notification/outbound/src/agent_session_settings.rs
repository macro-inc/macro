//! Postgres persistence for users' per-session agent notification settings.

use cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::agent_session_settings::{
    AgentSessionNotificationKind, AgentSessionNotificationSettings,
    AgentSessionNotificationSettingsRepository, AgentSessionSettingsWriteError,
};
use rootcause::Report;
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

/// The foreign key from a setting to its session. Only its violation means an
/// unknown session; any other failure, such as an unknown user, is an error.
const SESSION_FOREIGN_KEY: &str = "user_agent_session_notification_setting_session_id_fkey";

/// Adapter for the `user_agent_session_notification_setting` table.
#[derive(Clone)]
pub struct PgAgentSessionNotificationSettingsRepository(pub PgPool);

/// The table stores the kinds turned off, so a kind added later is on.
/// Stored event types this build does not know are skipped.
fn settings(disabled: Vec<String>) -> AgentSessionNotificationSettings {
    let disabled: BTreeSet<AgentSessionNotificationKind> = disabled
        .into_iter()
        .filter_map(|event_type| {
            event_type
                .parse()
                .inspect_err(|_| {
                    tracing::warn!(event_type, "Skipping unknown notification setting");
                })
                .ok()
        })
        .collect();
    AgentSessionNotificationSettings::with_disabled(&disabled)
}

fn write_error(error: sqlx::Error) -> AgentSessionSettingsWriteError {
    let constraint = error
        .as_database_error()
        .filter(|error| error.is_foreign_key_violation())
        .and_then(|error| error.constraint());
    if constraint == Some(SESSION_FOREIGN_KEY) {
        AgentSessionSettingsWriteError::UnknownSession
    } else {
        AgentSessionSettingsWriteError::Repository(error.into())
    }
}

impl AgentSessionNotificationSettingsRepository for PgAgentSessionNotificationSettingsRepository {
    async fn list(
        &self,
        user: MacroUserIdStr<'_>,
    ) -> Result<BTreeMap<Uuid, AgentSessionNotificationSettings>, Report> {
        let rows = sqlx::query!(
            r#"SELECT session_id, disabled_event_types
               FROM user_agent_session_notification_setting
               WHERE user_id = $1"#,
            user.as_ref()
        )
        .fetch_all(&self.0)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| (row.session_id, settings(row.disabled_event_types)))
            // A row whose only kinds off are ones this build doesn't know
            // turns nothing off here; leave it out, as the list promises.
            .filter(|(_, settings)| !settings.disabled().is_empty())
            .collect())
    }

    async fn set(
        &self,
        user: MacroUserIdStr<'_>,
        session_id: Uuid,
        settings: &AgentSessionNotificationSettings,
    ) -> Result<AgentSessionNotificationSettings, AgentSessionSettingsWriteError> {
        let disabled: Vec<String> = settings
            .disabled()
            .into_iter()
            .map(|kind| <&'static str>::from(kind).to_owned())
            .collect();

        if disabled.is_empty() {
            // A delete never checks the foreign key, so look for the session
            // here: an unknown one is refused whichever kinds are asked for.
            let session_exists = sqlx::query_scalar!(
                r#"WITH removed AS (
                       DELETE FROM user_agent_session_notification_setting
                       WHERE user_id = $1 AND session_id = $2
                   )
                   SELECT EXISTS (
                       SELECT 1 FROM agent_session WHERE id = $2
                   ) AS "exists!""#,
                user.as_ref(),
                session_id
            )
            .fetch_one(&self.0)
            .await
            .map_err(write_error)?;
            if !session_exists {
                return Err(AgentSessionSettingsWriteError::UnknownSession);
            }
        } else {
            sqlx::query!(
                r#"INSERT INTO user_agent_session_notification_setting
                       (user_id, session_id, disabled_event_types)
                   VALUES ($1, $2, $3::text[])
                   ON CONFLICT (user_id, session_id) DO UPDATE
                   SET disabled_event_types = EXCLUDED.disabled_event_types,
                       updated_at = NOW()"#,
                user.as_ref(),
                session_id,
                &disabled
            )
            .execute(&self.0)
            .await
            .map_err(write_error)?;
        }

        Ok(settings.clone())
    }
}

/// Each of the given users' own settings for a session, for ingress. Users
/// who turned nothing off are omitted.
pub(crate) async fn settings_for_recipients(
    pool: &PgPool,
    session_id: Uuid,
    user_ids: &[MacroUserIdStr<'_>],
) -> Result<HashMap<MacroUserIdStr<'static>, AgentSessionNotificationSettings>, Report> {
    let ids: Vec<String> = user_ids.iter().map(|id| id.to_string()).collect();
    let rows = sqlx::query!(
        r#"SELECT user_id, disabled_event_types
           FROM user_agent_session_notification_setting
           WHERE session_id = $1 AND user_id = ANY($2)"#,
        session_id,
        &ids
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let user_id = MacroUserIdStr::parse_from_str(&row.user_id)
                .map(CowLike::into_owned)
                .ok()?;
            Some((user_id, settings(row.disabled_event_types)))
        })
        .collect())
}

#[cfg(test)]
mod test;
