use chrono::{TimeZone, Utc};
use uuid::Uuid;
use {
    calendar_events_core::models::AttendeeResponseStatus,
    calendar_events_core::models::CalendarAttendee, calendar_events_core::models::CalendarEvent,
    calendar_events_core::models::CalendarOccurrence, calendar_events_core::models::EventReminders,
    calendar_events_core::models::EventStatus, calendar_events_core::models::EventTime,
    calendar_events_core::models::EventTransparency, calendar_events_core::models::EventType,
    calendar_events_core::models::EventVisibility, calendar_events_core::models::GuestPolicy,
    calendar_events_core::models::OccurrenceException,
    calendar_events_core::models::OccurrenceListing,
    calendar_events_core::models::ViewerCapabilities,
};

pub(crate) const EVENT_ID: Uuid = Uuid::from_u128(0x11);
pub(crate) const LINK_ID: Uuid = Uuid::from_u128(0x22);
pub(crate) const CALENDAR_ID: Uuid = Uuid::from_u128(0x33);

pub(crate) fn attendee(email: &str, status: AttendeeResponseStatus) -> CalendarAttendee {
    CalendarAttendee {
        email: email.to_owned(),
        display_name: None,
        response_status: status,
        is_organizer: false,
        is_optional: false,
        is_self: false,
        comment: None,
    }
}

pub(crate) fn series_event() -> CalendarEvent {
    let starts_at = Utc.with_ymd_and_hms(2026, 10, 6, 15, 0, 0).unwrap();
    CalendarEvent {
        id: EVENT_ID,
        owner_id: "macro|owner@example.com".to_owned(),
        ical_uid: "uid@example.com".to_owned(),
        calendar_id: Some(CALENDAR_ID),
        sources: Vec::new(),
        title: "Standup".to_owned(),
        description: None,
        location: None,
        status: EventStatus::Confirmed,
        visibility: EventVisibility::Default,
        transparency: EventTransparency::Opaque,
        event_type: EventType::Default,
        time: EventTime::Timed {
            starts_at,
            ends_at: starts_at + chrono::Duration::minutes(30),
            time_zone: Some("America/New_York".to_owned()),
        },
        recurrence_lines: vec!["RRULE:FREQ=DAILY".to_owned()],
        organizer_email: Some("owner@example.com".to_owned()),
        organizer_name: None,
        creator_email: None,
        creator_name: None,
        color_id: None,
        conference_url: None,
        conference_provider: None,
        sequence: 2,
        is_read_only: false,
        attendees: vec![attendee(
            "owner@example.com",
            AttendeeResponseStatus::Accepted,
        )],
        reminders: EventReminders::default(),
        guest_policy: GuestPolicy::default(),
        is_snapshot: false,
        viewer_can: ViewerCapabilities::NONE,
        created_at: starts_at,
        updated_at: starts_at,
    }
}

pub(crate) fn timed_listing(day: u32) -> OccurrenceListing {
    let starts_at = Utc.with_ymd_and_hms(2026, 10, day, 15, 0, 0).unwrap();
    let time = EventTime::Timed {
        starts_at,
        ends_at: starts_at + chrono::Duration::minutes(30),
        time_zone: None,
    };
    OccurrenceListing {
        event: series_event(),
        occurrence: CalendarOccurrence {
            event_id: EVENT_ID,
            occurrence_key: time.occurrence_key(),
            recurrence_id: Some(format!("{EVENT_ID}_{day}")),
            time,
            is_cancelled: false,
        },
        link_id: LINK_ID,
        exception: OccurrenceException::default(),
    }
}
