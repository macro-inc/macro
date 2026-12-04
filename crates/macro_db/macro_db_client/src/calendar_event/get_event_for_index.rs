//! The projection of a calendar event that the search index stores.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{Pool, Postgres};
use uuid::Uuid;

/// A calendar event series master, flattened for indexing.
#[derive(Debug, Clone)]
pub struct CalendarEventForIndex {
    pub id: Uuid,
    pub owner_id: String,
    /// The inbox link the canonical source belongs to; grants delegates.
    pub source_link_id: Uuid,
    pub ical_uid: String,
    pub title: String,
    /// Every copy's title, the canonical one included, so a search for a
    /// shared calendar's bracketed re-import finds the same entity.
    pub source_titles: Vec<String>,
    pub status: String,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    /// Whether the series carries any recurrence rule.
    pub is_recurring: bool,
    pub organizer_email: Option<String>,
    /// Who made the event. Google names a group calendar as the organizer of
    /// every event made on it, so on those events this names the person.
    pub creator_email: Option<String>,
    /// Attendee addresses, lowercased for the keyword filter.
    pub attendee_emails: Vec<String>,
    /// Every name the organizer goes by: the one the provider gives, the
    /// organizer's own guest row's, the one the event's inbox keeps for the
    /// address and the Macro profile's.
    pub organizer_names: Vec<String>,
    /// Every name an attendee goes by, by the same sources as
    /// `organizer_names`.
    pub attendee_names: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Read one event's indexable projection. `None` means the row is gone and the
/// caller should remove it from the index.
#[tracing::instrument(skip(db), err)]
pub async fn get_calendar_event_for_index(
    db: &Pool<Postgres>,
    event_id: Uuid,
) -> anyhow::Result<Option<CalendarEventForIndex>> {
    // The organizer's own guest row is read behind `OFFSET 0`: without it the
    // planner reaches it through `calendar_event_attendees_email_idx`
    // (`lower(email)`), reading that address's guest rows in every calendar.
    let row = sqlx::query!(
        r#"
        SELECT
            event.id AS "id!",
            event.owner_id AS "owner_id!",
            event.source_link_id AS "source_link_id!",
            event.ical_uid AS "ical_uid!",
            event.title AS "title!",
            event.status AS "status!",
            event.starts_at,
            event.ends_at,
            event.start_date,
            event.end_date,
            (cardinality(event.recurrence_lines) > 0) AS "is_recurring!",
            event.organizer_email,
            event.creator_email,
            event.created_at AS "created_at!",
            event.updated_at AS "updated_at!",
            COALESCE(
                (
                    SELECT array_agg(lower(attendee.email) ORDER BY lower(attendee.email))
                    FROM calendar_event_attendees attendee
                    WHERE attendee.event_id = event.id
                ),
                '{}'
            ) AS "attendee_emails!",
            COALESCE(
                (
                    SELECT array_agg(DISTINCT source.title ORDER BY source.title)
                    FROM calendar_event_sources source
                    WHERE source.event_id = event.id
                      AND source.title <> ''
                ),
                '{}'
            ) AS "source_titles!",
            COALESCE(
                (
                    SELECT array_agg(DISTINCT btrim(person.name) ORDER BY btrim(person.name))
                    FROM (
                        SELECT event.organizer_name AS name
                        UNION ALL
                        SELECT guest.display_name
                        FROM (
                            SELECT attendee.email, attendee.display_name
                            FROM calendar_event_attendees attendee
                            WHERE attendee.event_id = event.id
                            OFFSET 0
                        ) guest
                        WHERE lower(guest.email) = lower(event.organizer_email)
                        UNION ALL
                        SELECT contact.name
                        FROM email_contacts contact
                        WHERE contact.link_id = event.source_link_id
                          AND contact.email_address = lower(event.organizer_email)
                        UNION ALL
                        SELECT concat_ws(' ', NULLIF(info.first_name, 'N/A'), NULLIF(info.last_name, 'N/A'))
                        FROM macro_user account
                        JOIN macro_user_info info ON info.macro_user_id = account.id
                        WHERE account.email = lower(event.organizer_email)
                    ) person
                    WHERE btrim(person.name) <> ''
                      AND lower(btrim(person.name)) IS DISTINCT FROM lower(event.organizer_email)
                ),
                '{}'
            ) AS "organizer_names!",
            COALESCE(
                (
                    SELECT array_agg(DISTINCT btrim(person.name) ORDER BY btrim(person.name))
                    FROM calendar_event_attendees attendee
                    CROSS JOIN LATERAL (
                        SELECT attendee.display_name AS name
                        UNION ALL
                        SELECT contact.name
                        FROM email_contacts contact
                        WHERE contact.link_id = event.source_link_id
                          AND contact.email_address = lower(attendee.email)
                        UNION ALL
                        SELECT concat_ws(' ', NULLIF(info.first_name, 'N/A'), NULLIF(info.last_name, 'N/A'))
                        FROM macro_user account
                        JOIN macro_user_info info ON info.macro_user_id = account.id
                        WHERE account.email = lower(attendee.email)
                    ) person
                    WHERE attendee.event_id = event.id
                      AND btrim(person.name) <> ''
                      AND lower(btrim(person.name)) IS DISTINCT FROM lower(attendee.email)
                ),
                '{}'
            ) AS "attendee_names!"
        FROM calendar_events event
        WHERE event.id = $1
        "#,
        event_id,
    )
    .fetch_optional(db)
    .await?;

    Ok(row.map(|row| CalendarEventForIndex {
        id: row.id,
        owner_id: row.owner_id,
        source_link_id: row.source_link_id,
        ical_uid: row.ical_uid,
        title: row.title,
        source_titles: row.source_titles,
        status: row.status,
        starts_at: row.starts_at,
        ends_at: row.ends_at,
        start_date: row.start_date,
        end_date: row.end_date,
        is_recurring: row.is_recurring,
        organizer_email: row.organizer_email,
        creator_email: row.creator_email,
        attendee_emails: row.attendee_emails,
        organizer_names: row.organizer_names,
        attendee_names: row.attendee_names,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }))
}

#[cfg(test)]
mod test;
