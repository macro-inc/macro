use super::*;
use model_user::Language;

const ORIGIN: &str = "https://macro.com";

fn record(language: Option<Language>) -> BookingRecord {
    let start = starts_at();
    let event: calendar_scheduling_core::models::EventType = serde_json::from_value(serde_json::json!({"id":Uuid::new_v4(),"title":"Intro","slug":"intro","description":"","durationMinutes":30,"location":"","googleMeet":false,"enabled":true,"scheduleId":Uuid::nil(),"mode":"individual","hosts":[HOST],"beforeMinutes":0,"afterMinutes":0,"noticeMinutes":0,"horizonDays":30,"intervalMinutes":30,"dailyLimit":null,"requiresConfirmation":false,"questions":[]})).unwrap();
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
        calendar_event_id: Some(Uuid::from_u128(0x20)),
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

/// The booking's calendar, whose event holds `stored` as its description,
/// or is gone when it is `None`.
fn calendars(
    stored: Option<&str>,
) -> (
    MacroCalendars<FakeOccurrences, FakeMutations>,
    Arc<FakeMutations>,
) {
    let mutations = Arc::new(FakeMutations {
        stored: stored.map(str::to_owned),
        ..Default::default()
    });
    let calendars = MacroCalendars::new(
        Arc::new(FakeOccurrences {
            calendars: vec![],
            own_addresses: Vec::new(),
            listings: vec![],
            status: CalendarSyncStatus::Ready,
            health: CalendarSyncHealth {
                calendars: vec![],
                unlisted_inboxes: Vec::new(),
            },
            zone_of: |_| Ok(None),
            zone_reads: AtomicUsize::new(0),
        }),
        mutations.clone(),
        Some(ORIGIN.into()),
    );
    (calendars, mutations)
}

/// What moving `record` writes to the event's description, after checking
/// the move is one update that carries the new time.
async fn moved_description(record: &BookingRecord, stored: Option<&str>) -> Option<String> {
    let (calendars, mutations) = calendars(stored);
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
        moved_description(&moved, Some(&held)).await,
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
        moved_description(&german, Some(&already)).await,
        None,
        "the line is already in the guest's language"
    );
    assert_eq!(
        moved_description(&german, Some("The host removed the line.")).await,
        None
    );
    assert_eq!(
        moved_description(&german, None).await,
        None,
        "the event can't be read, and the booking still moves"
    );
}

#[tokio::test]
async fn a_booking_without_a_language_moves_without_reading_its_event() {
    let legacy = record(None);
    let (calendars, mutations) = calendars(Some("Manage this booking: elsewhere"));
    calendars.reschedule(&legacy).await.unwrap();
    assert_eq!(mutations.reads.load(Ordering::SeqCst), 0);
    assert_eq!(mutations.updated.lock().unwrap()[0].description, None);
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
