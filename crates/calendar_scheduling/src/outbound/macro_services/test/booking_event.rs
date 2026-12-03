use super::*;
use calendar_events::domain::models::CalendarMentionEvent;
use model_user::Language;

const ORIGIN: &str = "https://macro.com";
const EVENT: Uuid = Uuid::from_u128(0x20);

fn record(language: Option<Language>) -> BookingRecord {
    let start = starts_at();
    let event: crate::domain::models::EventType = serde_json::from_value(serde_json::json!({"id":Uuid::new_v4(),"title":"Intro","slug":"intro","description":"","durationMinutes":30,"location":"","googleMeet":false,"enabled":true,"scheduleId":Uuid::nil(),"mode":"individual","hosts":[HOST],"beforeMinutes":0,"afterMinutes":0,"noticeMinutes":0,"horizonDays":30,"intervalMinutes":30,"dailyLimit":null,"requiresConfirmation":false,"questions":[]})).unwrap();
    BookingRecord {
        revision: 0,
        event: event.clone(),
        schedule: Schedule {
            id: Uuid::nil(),
            name: "Work".into(),
            time_zone: chrono_tz::UTC,
            weekly: vec![],
            overrides: vec![],
        },
        profile_id: Uuid::new_v4(),
        token: Uuid::new_v4(),
        request_id: Uuid::new_v4(),
        calendar_event_id: Some(EVENT),
        calendar_id: Some(PRIMARY),
        operation: None,
        busy_start: start,
        busy_end: start + Duration::minutes(30),
        language,
        booking: Booking {
            id: Uuid::new_v4(),
            event_type_id: event.id,
            title: "Intro".into(),
            name: "Guest".into(),
            email: "guest@example.com".into(),
            starts_at: start,
            ends_at: start + Duration::minutes(30),
            time_zone: chrono_tz::UTC,
            hosts: vec![HOST.into()],
            status: BookingStatus::Confirmed,
            attendance: BookingAttendance::Unknown,
            reschedule_count: 0,
            rescheduled_at: None,
            abandoned_at: None,
            location: String::new(),
            answers: Default::default(),
            question_labels: Default::default(),
        },
    }
}

fn url(record: &BookingRecord) -> String {
    format!(
        "{ORIGIN}/app/booking/{}#{}",
        record.booking.id, record.token
    )
}

/// The host's own copy of the booking's event, or a copy someone shared
/// into a channel when `viewer_event_id` is `None`.
fn event_with(description: &str, viewer_event_id: Option<Uuid>) -> CalendarMentionPreview {
    CalendarMentionPreview::Accessible(Box::new(CalendarMentionEvent {
        viewer_event_id,
        viewer_copy: None,
        viewer_calendar_ids: vec![PRIMARY],
        title: "Intro — Guest".into(),
        description: Some(description.into()),
        time: EventTime::Timed {
            starts_at: starts_at(),
            ends_at: starts_at() + Duration::minutes(30),
            time_zone: None,
        },
        occurrence_key: None,
        is_recurring: false,
        location: None,
        organizer_email: Some(HOST_EMAIL.into()),
        organizer_name: None,
        attendee_count: 2,
        updated_at: starts_at(),
        can_request_to_join: false,
        join_request_status: None,
    }))
}

/// The booking's calendar, holding its event as `previews` resolve it.
fn calendars(
    previews: Option<Vec<CalendarMentionPreview>>,
) -> (
    MacroCalendars<FakeOccurrences, FakeMutations>,
    Arc<FakeMutations>,
) {
    let mutations = Arc::new(FakeMutations::default());
    let calendars = MacroCalendars::new(
        Arc::new(FakeOccurrences {
            calendars: vec![],
            listings: vec![],
            status: CalendarSyncStatus::Ready,
            health: CalendarSyncHealth {
                calendars: vec![],
                unlisted_inboxes: Vec::new(),
            },
            previews,
        }),
        mutations.clone(),
        Some(ORIGIN.into()),
    );
    (calendars, mutations)
}

/// What moving `record` writes to the event's description, after checking
/// the move is one update that carries the new time.
async fn moved_description(
    record: &BookingRecord,
    previews: Option<Vec<CalendarMentionPreview>>,
) -> Option<String> {
    let (calendars, mutations) = calendars(previews);
    calendars.reschedule(record).await.unwrap();
    let mut updated = mutations.updated.lock().unwrap();
    assert_eq!(updated.len(), 1, "the guest gets one updated invitation");
    let patch = updated.remove(0);
    assert!(patch.time.is_some());
    patch.description
}

#[tokio::test]
async fn a_booking_writes_its_management_line_in_the_guests_language() {
    let (calendars, mutations) = calendars(None);
    let german = record(Some(Language::German));
    calendars.create(&german, &german.event).await.unwrap();
    let unknown = record(None);
    calendars.create(&unknown, &unknown.event).await.unwrap();
    let created = mutations.created.lock().unwrap();
    let descriptions = created
        .iter()
        .map(|draft| draft.description.clone().unwrap_or_default())
        .collect::<Vec<_>>();
    assert!(
        descriptions[0].ends_with(&format!("\n\nDiese Buchung verwalten: {}", url(&german))),
        "{}",
        descriptions[0]
    );
    assert!(
        descriptions[1].ends_with(&format!("\n\nManage this booking: {}", url(&unknown))),
        "{}",
        descriptions[1]
    );
}

#[tokio::test]
async fn moving_a_booking_relabels_its_line_in_the_same_update_as_the_time() {
    let moved = record(Some(Language::French));
    let held = format!(
        "Bring the contract.\n\nManage this booking: {}\n\nParking is at the back.",
        url(&moved)
    );
    assert_eq!(
        moved_description(&moved, Some(vec![event_with(&held, Some(EVENT))])).await,
        Some(format!(
            "Bring the contract.\n\nGérer cette réservation : {}\n\nParking is at the back.",
            url(&moved)
        ))
    );
}

#[tokio::test]
async fn moving_a_booking_leaves_a_description_with_nothing_to_relabel_alone() {
    let german = record(Some(Language::German));
    let already = format!("Diese Buchung verwalten: {}", url(&german));
    assert_eq!(
        moved_description(&german, Some(vec![event_with(&already, Some(EVENT))])).await,
        None,
        "the line is already in the guest's language"
    );
    assert_eq!(
        moved_description(
            &german,
            Some(vec![event_with("The host removed the line.", Some(EVENT))])
        )
        .await,
        None
    );
    let shared = format!("Manage this booking: {}", url(&german));
    assert_eq!(
        moved_description(&german, Some(vec![event_with(&shared, None)])).await,
        None,
        "a channel's copy is not the event the host's calendar holds"
    );
    assert_eq!(
        moved_description(&german, Some(vec![])).await,
        None,
        "the event is gone from the host's calendar"
    );
    assert_eq!(
        moved_description(&record(None), None).await,
        None,
        "a booking from before languages were kept never reads its event"
    );
}

#[test]
fn a_language_this_build_does_not_know_reads_as_unknown() {
    let mut stored = serde_json::to_value(record(Some(Language::German))).unwrap();
    assert_eq!(stored["language"], "de");
    stored["language"] = "tlh".into();
    let read: BookingRecord = serde_json::from_value(stored.clone()).unwrap();
    assert_eq!(read.language, None);
    stored.as_object_mut().unwrap().remove("language");
    let read: BookingRecord = serde_json::from_value(stored).unwrap();
    assert_eq!(read.language, None);
}
