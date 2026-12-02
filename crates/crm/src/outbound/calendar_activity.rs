//! Bounded meeting-to-CRM matching with durable retries for source readiness.

use calendar_events::domain::team::crm::{SharedCalendarMeetingSource, SharedMeetingRead};
use sqlx::{PgPool, Postgres, Transaction};
use tracing::Instrument;
use uuid::Uuid;

use crate::domain::calendar_activity::{
    CalendarActivityStore, MeetingRecord, attendee_source, meeting_activity,
};

/// Primary database store and calendar-owned source authorization.
#[derive(Clone)]
pub struct PgCalendarActivity<S> {
    pool: PgPool,
    calendar: S,
}

impl<S: SharedCalendarMeetingSource<Transaction = Transaction<'static, Postgres>>>
    PgCalendarActivity<S>
{
    /// Compose over the shared primary database pool.
    pub fn new(pool: PgPool, calendar: S) -> Self {
        Self { pool, calendar }
    }

    /// Persist the topic change before acknowledging its offset.
    #[tracing::instrument(name = "crm.calendar_activity.enqueue", skip_all, fields(%event_id), err)]
    pub async fn enqueue(&self, event_id: Uuid, owner_id: &str) -> Result<(), rootcause::Report> {
        sqlx::query!(
            r#"
            INSERT INTO crm_calendar_activity_pending (event_id, owner_id, traceparent)
            VALUES ($1, $2, $3)
            ON CONFLICT (event_id) DO UPDATE
            SET owner_id = EXCLUDED.owner_id,
                traceparent = COALESCE(EXCLUDED.traceparent, crm_calendar_activity_pending.traceparent),
                ready_at = now(), attempts = 0,
                team_cursor = '00000000-0000-0000-0000-000000000000',
                kind_cursor = '', record_cursor = '00000000-0000-0000-0000-000000000000', attendee_cursor = '00000000-0000-0000-0000-000000000000'
        "#,
            event_id,
            owner_id,
            super::trace_context::current_traceparent()
        ).execute(&self.pool).await?;
        Ok(())
    }

    /// Claim one due page and retain source authorization through its commit.
    pub async fn process_next(&self) -> Result<bool, rootcause::Report> {
        let row = sqlx::query!(
            r#"
            WITH due AS (
                SELECT event_id FROM crm_calendar_activity_pending
                WHERE ready_at <= now() ORDER BY ready_at, event_id
                LIMIT 1 FOR UPDATE SKIP LOCKED
            )
            UPDATE crm_calendar_activity_pending job
            SET ready_at = clock_timestamp() + interval '30 seconds', attempts = attempts + 1
            FROM due WHERE job.event_id = due.event_id
            RETURNING job.event_id, job.owner_id, job.attempts, job.ready_at,
                job.team_cursor, job.kind_cursor, job.record_cursor, job.attendee_cursor, job.traceparent
        "#
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let span = tracing::info_span!(parent: None, "crm.calendar_activity.batch",
            event_id = %row.event_id, attempts = row.attempts,
            events = tracing::field::Empty, outcome = tracing::field::Empty,
            otel.status_code = tracing::field::Empty);
        super::trace_context::adopt_traceparent(row.traceparent.as_deref(), &span);
        let result = async {

        let mut tx = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'").execute(&mut *tx).await?;
        sqlx::query!("SET LOCAL lock_timeout = '2s'").execute(&mut *tx).await?;
        let owned = sqlx::query_scalar!(
            "SELECT ready_at FROM crm_calendar_activity_pending WHERE event_id = $1 FOR UPDATE",
            row.event_id
        ).fetch_optional(&mut *tx).await?;
        // The lease timestamp fences both retries and topic updates, even when
        // an update resets the retry counter to the same value as an older job.
        if owned != Some(row.ready_at) {
            tx.rollback().await?;
            tracing::Span::current().record("outcome", "superseded");
            return Ok(true);
        }
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            self.apply(&mut tx, row.event_id, &row.owner_id, Cursor {
                team: row.team_cursor,
                kind: row.kind_cursor.clone(),
                record: row.record_cursor,
                attendee: row.attendee_cursor,
            }),
        ).await.unwrap_or_else(|_| Err(rootcause::report!("calendar CRM activity timed out")));
        match outcome {
            Ok(Ready::Pending) => {
                if row.attempts % 64 == 0 {
                    tracing::warn!(event_id = %row.event_id, attempts = row.attempts,
                        "CRM calendar source is still awaiting certification");
                }
                let delay = 1_i32 << row.attempts.min(10);
                sqlx::query!(r#"
                    UPDATE crm_calendar_activity_pending
                    SET ready_at = now() + make_interval(secs => $2::integer)
                    WHERE event_id = $1 AND attempts = $3
                "#, row.event_id, delay, row.attempts).execute(&mut *tx).await?;
                tx.commit().await?;
                tracing::Span::current().record("outcome", "pending");
            }
            Ok(outcome @ (Ready::Page { .. } | Ready::Done(_))) => {
                let events = match &outcome {
                    Ready::Page { events, .. } | Ready::Done(events) => events,
                    Ready::Pending => unreachable!(),
                };
                activity::outbound::pg_activity_repo::insert_activities(&mut *tx, events).await?;
                tracing::Span::current().record("events", i64::try_from(events.len())?);
                match outcome {
                    Ready::Page { cursor, .. } => {
                        sqlx::query!(r#"
                            UPDATE crm_calendar_activity_pending
                            SET team_cursor = $2, kind_cursor = $3,
                                record_cursor = $4, attendee_cursor = $5, ready_at = now()
                            WHERE event_id = $1
                        "#, row.event_id, cursor.team, cursor.kind, cursor.record, cursor.attendee)
                            .execute(&mut *tx).await?;
                        tracing::Span::current().record("outcome", "advanced");
                    }
                    Ready::Done(_) => {
                        sqlx::query!(
                            "DELETE FROM crm_calendar_activity_pending WHERE event_id = $1",
                            row.event_id
                        ).execute(&mut *tx).await?;
                        tracing::Span::current().record("outcome", "completed");
                    }
                    Ready::Pending => unreachable!(),
                }
                tx.commit().await?;
            }
            Err(error) => {
                tx.rollback().await?;
                tracing::Span::current().record("outcome", "deferred");
                tracing::Span::current().record("otel.status_code", "ERROR");
                tracing::warn!(error = ?error, event_id = %row.event_id, "CRM calendar activity deferred");
                // The separately committed lease expires after 30 seconds.
            }
        }
        Ok(true)
        }.instrument(span.clone()).await;
        if let Err(error) = &result {
            span.record("outcome", "error");
            span.record("otel.status_code", "ERROR");
            tracing::warn!(parent: &span, error = ?error, "CRM calendar activity failed");
        }
        result
    }

    async fn apply(
        &self,
        transaction: &mut Transaction<'static, Postgres>,
        event_id: Uuid,
        owner_id: &str,
        cursor: Cursor,
    ) -> Result<Ready, rootcause::Report> {
        let teams = sqlx::query_scalar!(
            "SELECT team_id FROM team_user WHERE user_id = $1 ORDER BY team_id LIMIT 21",
            owner_id
        )
        .fetch_all(&mut **transaction)
        .await?;
        if teams.len() > 20 {
            return Err(rootcause::report!("calendar owner exceeds CRM team limit"));
        }
        for team in teams {
            if team < cursor.team || (team == cursor.team && cursor.kind == "z") {
                continue;
            }
            let (meeting_uid, attendees) = match self
                .calendar
                .read_shared_meeting(transaction, event_id, owner_id, team)
                .await?
            {
                SharedMeetingRead::Denied => continue,
                SharedMeetingRead::Pending => return Ok(Ready::Pending),
                SharedMeetingRead::Ready {
                    meeting_uid,
                    attendee_emails,
                } => (meeting_uid, attendee_emails),
            };
            // Macro user keys are canonical lowercase identities. Batch their
            // exact primary-key lookup rather than scanning a whole team's users.
            let principals: Vec<String> = attendees
                .iter()
                .map(|email| format!("macro|{email}"))
                .collect();
            let members: std::collections::HashSet<String> = sqlx::query_scalar!(
                "SELECT user_id FROM team_user WHERE user_id = ANY($1) AND team_id = $2",
                &principals,
                team,
            )
            .fetch_all(&mut **transaction)
            .await?
            .into_iter()
            .collect();
            // Sort by opaque address identity before selecting a page. Filtering
            // members cannot shift another attendee's durable cursor.
            let mut attendees: Vec<_> = attendees
                .into_iter()
                .filter(|email| !members.contains(&format!("macro|{email}")))
                .map(|email| (attendee_source(&email), email))
                .collect();
            attendees.sort_unstable_by_key(|(id, _)| *id);
            let Some((attendee_id, email)) = attendees.iter().find(|(id, _)| {
                team != cursor.team
                    || *id > cursor.attendee
                    || (*id == cursor.attendee && cursor.record != Uuid::nil())
            }) else {
                continue;
            };
            // A contact keyset belongs only to the attendee that produced it.
            let last_record = if team == cursor.team && *attendee_id == cursor.attendee {
                cursor.record
            } else {
                Uuid::nil()
            };
            let domain = email
                .split_once('@')
                .map(|(_, domain)| domain)
                .ok_or_else(|| rootcause::report!("invalid shared meeting attendee"))?;
            let mut records = std::collections::BTreeSet::new();
            if let Some(company) = sqlx::query_scalar!(
                r#"
                SELECT company.id FROM (
                    SELECT company_id FROM crm_domains
                    WHERE team_id = $1 AND lower(domain) = $2 LIMIT 1 OFFSET 0
                ) matched
                CROSS JOIN LATERAL (
                    SELECT id FROM crm_companies
                    WHERE id = matched.company_id AND team_id = $1 AND NOT hidden OFFSET 0
                ) company
                "#,
                team,
                domain,
            )
            .fetch_optional(&mut **transaction)
            .await?
            {
                records.insert(MeetingRecord::Company(company));
            }

            // Page raw address matches before checking team ownership. The
            // cursor advances even across foreign/hidden records, so a popular
            // address never causes an all-matches sort on every output page.
            let rows = sqlx::query!(
                r#"
                SELECT held.contact_id AS "scanned_id!", contact.id AS "contact_id?",
                       contact.company_id AS "parent_id?", company.id AS "company_id?"
                FROM (
                    SELECT contact_id FROM crm_contact_emails
                    WHERE email = $1 AND contact_id > $2
                    ORDER BY contact_id LIMIT 126 OFFSET 0
                ) held
                LEFT JOIN LATERAL (
                    SELECT id, company_id FROM crm_contacts
                    WHERE id = held.contact_id AND team_id = $3 AND NOT hidden OFFSET 0
                ) contact ON true
                LEFT JOIN LATERAL (
                    SELECT id FROM crm_companies
                    WHERE id = contact.company_id AND team_id = $3 AND NOT hidden OFFSET 0
                ) company ON true
                ORDER BY held.contact_id
                "#,
                email,
                last_record,
                team,
            )
            .fetch_all(&mut **transaction)
            .await?;
            let has_more = rows.len() > 125;
            let mut scanned = last_record;
            for row in rows.into_iter().take(125) {
                scanned = row.scanned_id;
                if let Some(contact) = row.contact_id
                    && (row.parent_id.is_none() || row.company_id.is_some())
                {
                    records.insert(MeetingRecord::Contact(contact));
                    if let Some(company) = row.company_id {
                        records.insert(MeetingRecord::Company(company));
                    }
                }
            }
            let (next_record, kind) = if has_more {
                (scanned, "contact")
            } else if attendees.iter().any(|(id, _)| id > attendee_id) {
                (Uuid::nil(), "contact")
            } else {
                (Uuid::nil(), "z")
            };
            let at = chrono::Utc::now();
            return Ok(Ready::Page {
                events: records
                    .into_iter()
                    .map(|record| meeting_activity(&meeting_uid, team, record, at))
                    .collect(),
                cursor: Cursor {
                    team,
                    kind: kind.to_owned(),
                    record: next_record,
                    attendee: *attendee_id,
                },
            });
        }
        Ok(Ready::Done(Vec::new()))
    }
}

struct Cursor {
    team: Uuid,
    kind: String,
    record: Uuid,
    attendee: Uuid,
}

enum Ready {
    Pending,
    Page {
        events: Vec<activity::Activity>,
        cursor: Cursor,
    },
    Done(Vec<activity::Activity>),
}

impl<S: SharedCalendarMeetingSource<Transaction = Transaction<'static, Postgres>>>
    CalendarActivityStore for PgCalendarActivity<S>
{
    async fn enqueue(&self, event_id: Uuid, owner_id: &str) -> Result<(), rootcause::Report> {
        PgCalendarActivity::enqueue(self, event_id, owner_id).await
    }
    async fn process_next(&self) -> Result<bool, rootcause::Report> {
        PgCalendarActivity::process_next(self).await
    }
}
