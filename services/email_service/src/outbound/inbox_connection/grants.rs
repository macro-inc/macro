use super::*;
use anyhow::Context;
use email_links_core::ports::LinkWrites;
use std::sync::Arc;
use {
    calendar_events_core::models::AppliedGoogleGrant,
    calendar_events_core::models::CalendarGrantIntent,
    calendar_events_core::models::GoogleScopeSet, calendar_events_core::ports::CalendarRepository,
    calendar_events_core::service::CalendarService, macro_event_broker_core::MacroEventBroker,
    macro_event_broker_core::NoopMacroEventBroker,
};

pub struct GoogleConnectionGrants<R, B = NoopMacroEventBroker> {
    pub db: sqlx::PgPool,
    pub calendar: Arc<CalendarService<R, B>>,
}

impl<R: CalendarRepository, B: MacroEventBroker> ConnectionGrants for GoogleConnectionGrants<R, B> {
    async fn unrecorded(&self, link: Uuid) -> bool {
        has_unrecorded_google_grant(&self.db, link).await
    }

    async fn apply(
        &self,
        email_link_id: Uuid,
        granted_scopes: &[String],
        intent: CalendarGrantIntent,
    ) -> Result<AppliedGoogleGrant, ConnectionError> {
        self.calendar
            .apply_google_grant(
                email_link_id,
                GoogleScopeSet::from_scopes(granted_scopes.iter().cloned()),
                intent,
            )
            .await
            .map_err(|error| {
                ConnectionError::DatabaseError(anyhow::anyhow!(
                    "failed to apply Google grant to email link: {error:?}"
                ))
            })
    }

    async fn consume(&self, in_progress_link_id: Uuid) -> Result<(), ConnectionError> {
        macro_db_client::in_progress_user_link::delete_in_progress_user_link(
            &self.db,
            &in_progress_link_id,
        )
        .await
        .context("Failed to consume applied Google grant")?;
        Ok(())
    }

    async fn clear_reauth(&self, email_link_id: Uuid) {
        let cleared = email_links_outbound::PgEmailLinks::new(self.db.clone()).clear_needs_reauth(email_link_id)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, link_id = %email_link_id, "failed to clear the reauth flag after a completed consent");
            })
            .is_ok();
        if cleared {
            email_outbound::mailbox_pg::parked_work_recovery::resume_link(&self.db, email_link_id)
                .await;
        }
    }
}

/// Returns false when the link is missing or the lookup fails so token discovery remains
/// best-effort on the authentication path.
pub(crate) async fn has_unrecorded_google_grant(db: &sqlx::PgPool, link_id: Uuid) -> bool {
    sqlx::query_scalar!(
        r#"
        SELECT COALESCE(g.grant_version, 0) = 0 AS "unrecorded!"
        FROM email_links l
        LEFT JOIN email_link_google_scopes g ON g.link_id = l.id
        WHERE l.id = $1
        "#,
        link_id,
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten()
    .unwrap_or(false)
}
