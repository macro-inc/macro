//! Current membership and provider-source certification for CRM activity.

use crate::domain::{
    models::{CalendarOccurrence, EventStatus},
    team::{
        TeamSourceOccurrence,
        crm::{SharedMeetingRead, meeting_attendees},
    },
};
use rootcause::Report;
use serde::Deserialize;
use uuid::Uuid;

use super::{PgCalendarTeamRepository, SourceSnapshot};

#[derive(Deserialize)]
struct SnapshotOccurrence {
    #[serde(rename = "occurrences")]
    occurrences: Vec<CalendarOccurrence>,
}

impl PgCalendarTeamRepository {
    /// Read a current meeting without retaining authorization after this call.
    pub async fn meeting_for_crm(
        &self,
        event_id: Uuid,
        owner_id: &str,
        team_id: Uuid,
    ) -> Result<SharedMeetingRead, Report> {
        let mut transaction = self.pool.begin().await?;
        let result = self
            .meeting_for_crm_in(&mut transaction, event_id, owner_id, team_id)
            .await?;
        transaction.commit().await?;
        Ok(result)
    }

    #[tracing::instrument(name = "calendar.crm_source_access", skip_all, fields(%event_id), err)]
    async fn meeting_for_crm_in(
        &self,
        transaction: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        event_id: Uuid,
        owner_id: &str,
        team_id: Uuid,
    ) -> Result<SharedMeetingRead, Report> {
        // Start at the requested event and member before reading their policy.
        // These locks keep revocation serialized with the activity transaction.
        let meeting_uid = sqlx::query_scalar!(
            r#"
            SELECT calendar_meeting_uid(event.ical_uid) AS "meeting_uid!"
            FROM (
                SELECT id, owner_id, ical_uid FROM calendar_events
                WHERE id = $1 FOR SHARE OFFSET 0
            ) event
            CROSS JOIN LATERAL (
                SELECT user_id, team_id FROM team_user
                WHERE user_id = event.owner_id FOR SHARE OFFSET 0
            ) member
            CROSS JOIN LATERAL (
                SELECT sharing FROM calendar_team_sharing
                WHERE user_id = member.user_id FOR SHARE OFFSET 0
            ) policy
            WHERE event.owner_id = $2 AND member.team_id = $3 AND policy.sharing = 'all'
            "#,
            event_id,
            owner_id,
            team_id,
        )
        .fetch_optional(&mut **transaction)
        .await?;
        let Some(meeting_uid) = meeting_uid else {
            return Ok(SharedMeetingRead::Denied);
        };
        let source_ids = sqlx::query_scalar!(
            "SELECT id FROM calendar_event_sources WHERE event_id = $1 ORDER BY id LIMIT 33 FOR SHARE",
            event_id,
        )
        .fetch_all(&mut **transaction)
        .await?;
        if source_ids.is_empty() {
            return Ok(SharedMeetingRead::Denied);
        }
        if source_ids.len() > 32 {
            return Err(rootcause::report!("calendar meeting exceeds source limit"));
        }

        // Fence every source/account/calendar lookup by its already-bounded key.
        // Otherwise stale statistics can scan all calendars before LIMIT applies.
        let rows = sqlx::query!(
            r#"
            SELECT source.id, source.normalized_payload AS "snapshot!",
                   calendar.name AS "calendar_name!", calendar.id AS "calendar_id!",
                   calendar.time_zone,
                   COALESCE(account.sync_status IN ('ready', 'syncing')
                     AND account.last_sync_error IS NULL
                     AND account.last_synced_at > now() - interval '15 minutes'
                     AND calendar.synced_at IS NOT NULL
                     AND calendar.last_sync_error IS NULL
                     AND calendar.snapshot_normalization_version >= 1, false) AS "ready!",
                   source.provider_access_role IS NOT NULL
                     AND source.provider_access_role IS NOT DISTINCT FROM calendar.access_role AS "verified!"
            FROM unnest($1::uuid[]) requested(id)
            CROSS JOIN LATERAL (
                SELECT id, normalized_payload, account_id, calendar_id, provider_access_role
                FROM calendar_event_sources WHERE id = requested.id OFFSET 0
            ) source
            CROSS JOIN LATERAL (
                SELECT account.id, account.sync_status, account.last_sync_error, account.last_synced_at
                FROM (
                    SELECT id, owner_id, email_link_id, sync_status, last_sync_error, last_synced_at
                    FROM calendar_accounts WHERE id = source.account_id FOR SHARE OFFSET 0
                ) account
                WHERE account.sync_status <> 'disabled'
                  AND (account.owner_id = $2 OR EXISTS (
                      SELECT 1 FROM macro_user_links link
                      WHERE link.link_id = account.email_link_id AND link.primary_macro_id = $2
                      FOR SHARE OF link
                  ))
                OFFSET 0
            ) account
            CROSS JOIN LATERAL (
                SELECT calendar.id, calendar.name, calendar.time_zone, calendar.synced_at,
                       calendar.last_sync_error, calendar.snapshot_normalization_version, calendar.access_role
                FROM (
                    SELECT id, account_id, is_deleted, name, time_zone, synced_at,
                           last_sync_error, snapshot_normalization_version, access_role
                    FROM calendars WHERE id = source.calendar_id FOR SHARE OFFSET 0
                ) calendar
                WHERE calendar.account_id = account.id AND NOT calendar.is_deleted
                OFFSET 0
            ) calendar
            "#,
            &source_ids,
            owner_id,
        )
        .fetch_all(&mut **transaction)
        .await?;
        if rows.is_empty() {
            return Ok(SharedMeetingRead::Denied);
        }
        if rows.iter().any(|row| !row.ready) {
            return Ok(SharedMeetingRead::Pending);
        }
        let mut addresses = std::collections::BTreeSet::new();
        for row in rows {
            if !row.verified {
                continue;
            }
            let snapshot: SourceSnapshot = serde_json::from_value(row.snapshot.clone())?;
            let occurrences: SnapshotOccurrence = serde_json::from_value(row.snapshot)?;
            if snapshot.event.status == EventStatus::Cancelled {
                continue;
            }
            if occurrences.occurrences.len() > 256 {
                return Err(rootcause::report!(
                    "calendar meeting exceeds occurrence limit"
                ));
            }
            for occurrence in occurrences.occurrences {
                let source = TeamSourceOccurrence {
                    shared_by: owner_id.to_owned(),
                    source_id: row.id,
                    calendar_id: row.calendar_id,
                    calendar_name: row.calendar_name.clone(),
                    calendar_time_zone: row.time_zone.clone(),
                    contributes_to_availability: false,
                    owner_emails: Vec::new(),
                    event: snapshot.event.clone(),
                    overrides: snapshot.overrides.clone(),
                    occurrence,
                };
                let visible = meeting_attendees(std::slice::from_ref(&source))
                    .ok_or_else(|| rootcause::report!("calendar meeting exceeds attendee limit"))?;
                addresses.extend(visible);
                if addresses.len() > 200 {
                    return Err(rootcause::report!(
                        "calendar meeting exceeds attendee limit"
                    ));
                }
            }
        }
        if addresses.is_empty() {
            return Ok(SharedMeetingRead::Denied);
        }
        Ok(SharedMeetingRead::Ready {
            meeting_uid,
            attendee_emails: addresses.into_iter().collect(),
        })
    }
}

impl crate::domain::team::crm::SharedCalendarMeetingSource for PgCalendarTeamRepository {
    type Transaction = sqlx::Transaction<'static, sqlx::Postgres>;

    async fn read_shared_meeting(
        &self,
        transaction: &mut Self::Transaction,
        event_id: Uuid,
        owner_id: &str,
        team_id: Uuid,
    ) -> Result<SharedMeetingRead, Report> {
        self.meeting_for_crm_in(transaction, event_id, owner_id, team_id)
            .await
    }
}
