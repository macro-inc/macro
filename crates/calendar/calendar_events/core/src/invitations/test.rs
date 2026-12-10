use super::*;

fn revision(sequence: u32, hour: Option<i64>, cancelled: bool) -> InvitationRevision {
    let stamp = chrono::DateTime::parse_from_rfc3339("2026-09-24T17:00:00Z")
        .unwrap()
        .to_utc();
    InvitationRevision {
        sequence,
        last_modified: hour.map(|hour| stamp + chrono::Duration::hours(hour)),
        cancelled,
    }
}

#[test]
fn undated_cancellations_survive_timestamped_requests() {
    let request = revision(2, Some(0), false);
    assert!(revision(2, None, true).ordering_key() > request.ordering_key());
    assert!(request.ordering_key() > revision(2, Some(-1), true).ordering_key());
    assert!(revision(3, Some(-1), false).ordering_key() > revision(2, None, true).ordering_key());
}

#[test]
fn a_series_cancellation_cancels_its_instances() {
    let mut identity = InvitationIdentity {
        uid: "series".into(),
        preferred_link_id: Uuid::now_v7(),
        occurrence_key: Some("2026-09-24T17:00:00Z".into()),
        unresolved_instance: false,
        revision: revision(8, None, false),
        series_revision: None,
        organizer_email: None,
    };
    assert!(!identity.is_cancelled());
    identity.series_revision = Some(revision(2, None, true));
    assert!(identity.is_cancelled());
}

#[test]
fn invitation_can_respond_agrees_with_viewer_capabilities_on_linked_and_restricted_copies() {
    use crate::models::{
        AttendeeResponseStatus, CalendarAttendee, CalendarProvider, EventReminders, EventTime,
        EventTransparency, EventType, EventVisibility, GuestPolicy, InboxOwnership,
        ViewerCapabilities,
    };
    use chrono::TimeZone as _;

    let link_id = Uuid::from_u128(42);
    let starts_at = chrono::Utc.with_ymd_and_hms(2026, 12, 9, 15, 0, 0).unwrap();
    let time = EventTime::Timed {
        starts_at,
        ends_at: starts_at + chrono::Duration::hours(1),
        time_zone: Some("UTC".to_string()),
    };
    let identity = InvitationIdentity {
        uid: "invite-1".into(),
        preferred_link_id: link_id,
        occurrence_key: None,
        unresolved_instance: false,
        revision: revision(1, None, false),
        series_revision: None,
        organizer_email: Some("host@example.com".into()),
    };
    let attendee = |email: &str, is_organizer: bool| CalendarAttendee {
        email: email.to_string(),
        display_name: None,
        response_status: AttendeeResponseStatus::NeedsAction,
        is_organizer,
        is_optional: false,
        is_self: false,
        comment: None,
    };
    let candidate = |provider: CalendarProvider,
                     organizer: &str,
                     attendees: Vec<CalendarAttendee>,
                     is_snapshot: bool| InvitationCandidate {
        inbox: OwnedInbox {
            link_id,
            email: "linked@example.com".to_string(),
            provider,
            writable_calendar_ids: Vec::new(),
            ownership: InboxOwnership::Linked,
        },
        event: CalendarEvent {
            id: Uuid::from_u128(1),
            owner_id: "macro|linked@example.com".to_string(),
            ical_uid: "invite-1".to_string(),
            calendar_id: Some(Uuid::from_u128(2)),
            sources: Vec::new(),
            title: "Sync".to_string(),
            description: None,
            location: None,
            status: EventStatus::Confirmed,
            visibility: EventVisibility::Default,
            transparency: EventTransparency::Opaque,
            event_type: EventType::Default,
            time: time.clone(),
            recurrence_lines: Vec::new(),
            organizer_email: Some(organizer.to_string()),
            organizer_name: None,
            creator_email: None,
            creator_name: None,
            color_id: None,
            conference_url: None,
            conference_provider: None,
            sequence: 1,
            is_read_only: false,
            attendees,
            reminders: EventReminders::default(),
            guest_policy: GuestPolicy::default(),
            is_snapshot,
            viewer_can: ViewerCapabilities::NONE,
            created_at: starts_at,
            updated_at: starts_at,
        },
        series_sequence: 1,
        series_updated_at: starts_at,
        series_cancelled: false,
        occurrence: CalendarOccurrence {
            event_id: Uuid::from_u128(1),
            occurrence_key: starts_at.to_rfc3339(),
            recurrence_id: None,
            time: time.clone(),
            is_cancelled: false,
        },
    };

    let linked_guest = decide(
        &identity,
        vec![candidate(
            CalendarProvider::Google,
            "host@example.com",
            vec![
                attendee("host@example.com", true),
                attendee("linked@example.com", false),
            ],
            false,
        )],
        false,
    );
    assert!(matches!(
        linked_guest,
        InvitationResolution::Resolved {
            ref responding_email,
            can_respond: true,
            ref event,
            ..
        } if responding_email == "linked@example.com" && event.viewer_can.rsvp
    ));

    let snapshot = decide(
        &identity,
        vec![candidate(
            CalendarProvider::Google,
            "host@example.com",
            vec![attendee("linked@example.com", false)],
            true,
        )],
        false,
    );
    assert!(matches!(
        snapshot,
        InvitationResolution::Resolved {
            can_respond: false,
            ..
        }
    ));

    let mut organizer_identity = identity;
    organizer_identity.organizer_email = Some("linked@example.com".into());
    let solo_google_organizer = decide(
        &organizer_identity,
        vec![candidate(
            CalendarProvider::Google,
            "linked@example.com",
            vec![attendee("linked@example.com", true)],
            false,
        )],
        false,
    );
    assert!(matches!(
        solo_google_organizer,
        InvitationResolution::Resolved {
            can_respond: false,
            ..
        }
    ));

    let outlook_organizer = decide(
        &organizer_identity,
        vec![candidate(
            CalendarProvider::Outlook,
            "linked@example.com",
            vec![
                attendee("linked@example.com", true),
                attendee("guest@example.com", false),
            ],
            false,
        )],
        false,
    );
    assert!(matches!(
        outlook_organizer,
        InvitationResolution::Resolved {
            can_respond: false,
            ..
        }
    ));
}
