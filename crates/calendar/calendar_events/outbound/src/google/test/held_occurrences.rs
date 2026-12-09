use super::*;
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{method, path, query_param},
};

const SERIES: &str = "weekly";
const ICAL_UID: &str = "weekly@example.com";
const FIRST: &str = "weekly_20261215T200000Z";
const SECOND: &str = "weekly_20261222T200000Z";
const GUEST: &str = "guest@example.com";
const EVENTS: &str = "/calendars/primary/events";

fn target() -> ProviderCalendarTarget {
    let starts_at = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let ends_at = DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    ProviderCalendarTarget {
        binding: None,
        provider: calendar_events_core::models::CalendarProvider::Google,
        observed_access_role: Some("owner".to_owned()),
        owner_id: format!("macro|{GUEST}"),
        email_link_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_owned(),
        is_read_only: false,
        range: OccurrenceRange {
            starts_at,
            ends_at,
            start_date: starts_at.date_naive(),
            end_date: ends_at.date_naive(),
        },
    }
}

/// The occurrence of the weekly series starting on `day` of December 2026
/// as Google returns it on the guest's primary calendar (local offset with
/// `timeZone: "UTC"`, `sequence: 0`), answered `response`.
fn occurrence(id: &str, day: u32, response: &str) -> serde_json::Value {
    let start = format!("2026-12-{day:02}T15:00:00-05:00");
    let end = format!("2026-12-{day:02}T15:30:00-05:00");
    serde_json::json!({
        "kind": "calendar#event",
        "etag": "\"3593196759525150\"",
        "id": id,
        "status": "confirmed",
        "created": "2026-12-06T23:04:15.000Z",
        "updated": "2026-12-06T23:06:19.762Z",
        "summary": "Weekly sync",
        "creator": {"email": "host@example.com"},
        "organizer": {"email": "host@example.com"},
        "start": {"dateTime": start, "timeZone": "UTC"},
        "end": {"dateTime": end, "timeZone": "UTC"},
        "recurringEventId": SERIES,
        "originalStartTime": {"dateTime": start, "timeZone": "UTC"},
        "iCalUID": ICAL_UID,
        "sequence": 0,
        "attendees": [
            {"email": "host@example.com", "organizer": true, "responseStatus": "accepted"},
            {"email": GUEST, "self": true, "responseStatus": response}
        ],
        "reminders": {"useDefault": true},
        "eventType": "default"
    })
}

/// An uninvited occurrence tombstone as Google returns it in both the
/// `syncToken` feed and `events.get(instance)`: 200 OK with synthetic Y2K
/// times, `transparency: "transparent"`, `recurringEventId`, and `iCalUID`,
/// and no `attendees`.
fn tombstone(id: &str, day: u32, ical_uid: Option<&str>) -> serde_json::Value {
    let mut tombstone = serde_json::json!({
        "kind": "calendar#event",
        "etag": "\"3593472391141790\"",
        "id": id,
        "status": "cancelled",
        "updated": "2026-12-08T13:23:15.570Z",
        "start": {"dateTime": "1999-12-31T19:00:00-05:00", "timeZone": "UTC"},
        "end": {"dateTime": "2000-01-01T19:00:00-05:00", "timeZone": "UTC"},
        "recurringEventId": SERIES,
        "originalStartTime": {"dateTime": format!("2026-12-{day:02}T15:00:00-05:00"), "timeZone": "UTC"},
        "transparency": "transparent"
    });
    if let Some(ical_uid) = ical_uid {
        tombstone["iCalUID"] = serde_json::json!(ical_uid);
    }
    tombstone
}

/// Stripped cancelled exception tombstone Google still includes in
/// `events.list(iCalUID=..., singleEvents=false, showDeleted=false)`.
fn ical_uid_listing_tombstone(id: &str, day: u32) -> serde_json::Value {
    serde_json::json!({
        "kind": "calendar#event",
        "etag": "\"3593472391141790\"",
        "id": id,
        "status": "cancelled",
        "recurringEventId": SERIES,
        "originalStartTime": {"dateTime": format!("2026-12-{day:02}T15:00:00-05:00"), "timeZone": "UTC"}
    })
}

fn master_not_found() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(serde_json::json!({
        "error": {
            "errors": [{"domain": "global", "reason": "notFound", "message": "Not Found"}],
            "code": 404,
            "message": "Not Found"
        }
    }))
}

fn listing(items: Vec<serde_json::Value>) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(serde_json::json!({"items": items, "nextSyncToken": "next"}))
}

/// What the guest's calendar answers for the series master: 404 (Google's real
/// response for a one-occurrence guest) or a cancelled tombstone.
fn absent_masters() -> [ResponseTemplate; 2] {
    [
        master_not_found(),
        ResponseTemplate::new(200)
            .set_body_json(serde_json::json!({"id": SERIES, "status": "cancelled"})),
    ]
}

/// A Google calendar invited to only the occurrences it `holds` of the
/// weekly series, whose change feed delivers `changes`.
async fn guest_calendar(
    master: ResponseTemplate,
    holds: Vec<serde_json::Value>,
    changes: Vec<serde_json::Value>,
) -> (MockServer, GoogleCalendarClient<UnmeteredGate>) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(EVENTS))
        .and(query_param("syncToken", "previous"))
        .respond_with(listing(changes))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(EVENTS))
        .and(query_param("iCalUID", ICAL_UID))
        .respond_with(listing(holds.clone()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{EVENTS}/{SERIES}")))
        .respond_with(master)
        .mount(&server)
        .await;
    for held in holds {
        let id = held["id"].as_str().unwrap().to_owned();
        Mock::given(method("GET"))
            .and(path(format!("{EVENTS}/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(held.clone()))
            .mount(&server)
            .await;
        if held["status"].as_str() != Some("cancelled") {
            let mut answered = held;
            answered["attendees"][1]["responseStatus"] = serde_json::json!("accepted");
            Mock::given(method("PATCH"))
                .and(path(format!("{EVENTS}/{id}")))
                .respond_with(ResponseTemplate::new(200).set_body_json(answered))
                .mount(&server)
                .await;
        }
    }
    let client = GoogleCalendarClient {
        client: Client::new(),
        gate: UnmeteredGate,
        api_base: server.uri(),
    };
    (server, client)
}

async fn incremental_sync(client: &GoogleCalendarClient<UnmeteredGate>) -> GoogleEventSyncBatch {
    client
        .sync_events(
            "token",
            GoogleEventSyncContext {
                target: target(),
                sync_token: Some("previous".to_owned()),
                plan: GoogleSyncPlan::Incremental,
            },
        )
        .await
        .unwrap()
}

async fn patched_ids(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request: &&Request| request.method.as_str() == "PATCH")
        .map(|request| {
            request
                .url
                .path()
                .trim_start_matches(&format!("{EVENTS}/"))
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn an_occurrence_invite_syncs_with_the_occurrence_standing_in_for_its_series() {
    for master in absent_masters() {
        let (_server, client) = guest_calendar(
            master,
            vec![occurrence(FIRST, 15, "needsAction")],
            vec![occurrence(FIRST, 15, "needsAction")],
        )
        .await;

        let batch = incremental_sync(&client).await;

        assert!(batch.cancelled_provider_event_ids.is_empty());
        let [upsert] = batch.upserts.as_slice() else {
            panic!("the occurrence should sync as one meeting");
        };
        let source = upsert.source.details();
        assert_eq!(source.provider_event_id, FIRST);
        assert_eq!(source.provider_recurring_event_id.as_deref(), Some(SERIES));
        assert_eq!(upsert.event.ical_uid, ICAL_UID);
        assert_eq!(upsert.event.title, "Weekly sync");
        assert!(upsert.event.recurrence_lines.is_empty());
        let keys: Vec<_> = upsert
            .occurrences
            .iter()
            .map(|occurrence| occurrence.occurrence_key.as_str())
            .collect();
        assert_eq!(keys, ["2026-12-15T20:00:00+00:00"]);
    }
}

#[tokio::test]
async fn an_occurrence_the_guest_is_uninvited_from_leaves_with_its_series() {
    for ical_uid in [None, Some(ICAL_UID)] {
        // Google's `events.list(iCalUID, showDeleted=false)` still returns the
        // cancelled exception tombstone when all occurrences are removed.
        let holds = if ical_uid.is_some() {
            vec![ical_uid_listing_tombstone(FIRST, 15)]
        } else {
            Vec::new()
        };
        let (_server, client) = guest_calendar(
            master_not_found(),
            holds,
            vec![tombstone(FIRST, 15, ical_uid)],
        )
        .await;

        let batch = incremental_sync(&client).await;

        assert!(batch.upserts.is_empty());
        assert_eq!(batch.cancelled_provider_event_ids, [SERIES]);
    }
}

#[tokio::test]
async fn uninvited_from_one_occurrence_the_guest_keeps_the_other() {
    let (_server, client) = guest_calendar(
        master_not_found(),
        vec![
            occurrence(SECOND, 22, "needsAction"),
            ical_uid_listing_tombstone(FIRST, 15),
        ],
        vec![tombstone(FIRST, 15, Some(ICAL_UID))],
    )
    .await;

    let batch = incremental_sync(&client).await;

    assert!(batch.cancelled_provider_event_ids.is_empty());
    let [upsert] = batch.upserts.as_slice() else {
        panic!("the occurrence still held should stand in for the series");
    };
    assert_eq!(upsert.source.details().provider_event_id, SECOND);
    assert_eq!(upsert.occurrences.len(), 1);
}

#[tokio::test]
async fn an_occurrence_outside_the_synced_window_is_not_kept() {
    let mut early = occurrence(FIRST, 15, "needsAction");
    early["start"] =
        serde_json::json!({"dateTime": "2026-11-15T15:00:00-05:00", "timeZone": "UTC"});
    early["end"] = serde_json::json!({"dateTime": "2026-11-15T15:30:00-05:00", "timeZone": "UTC"});
    let (_server, client) =
        guest_calendar(master_not_found(), vec![early.clone()], vec![early]).await;

    let batch = incremental_sync(&client).await;

    assert!(batch.upserts.is_empty());
    assert_eq!(batch.cancelled_provider_event_ids, [SERIES]);
}

#[test]
fn a_full_snapshot_and_a_series_refresh_pick_the_same_stand_in() {
    let held: Vec<GoogleEvent> = [
        occurrence(SECOND, 22, "accepted"),
        occurrence(FIRST, 15, "needsAction"),
    ]
    .into_iter()
    .map(|value| serde_json::from_value(value).unwrap())
    .collect();

    let snapshot = map_snapshot(&target(), held.clone(), held.clone()).unwrap();
    let refreshed = map_held_occurrences(&target(), held, HeldWindowPolicy::InWindowOnly)
        .unwrap()
        .unwrap();

    let [from_snapshot] = snapshot.upserts.as_slice() else {
        panic!("the snapshot should hold one meeting");
    };
    assert_eq!(from_snapshot.source.details().provider_event_id, FIRST);
    assert_eq!(refreshed.source.details().provider_event_id, FIRST);
    assert_eq!(snapshot.observed_provider_event_ids, [FIRST]);
    assert_eq!(from_snapshot.occurrences.len(), refreshed.occurrences.len());
}

#[tokio::test]
async fn a_guest_answers_the_occurrence_they_hold_without_the_series() {
    let scopes = [
        CalendarRsvpScope::ThisEvent {
            recurrence_id: "2026-12-15T20:00:00+00:00".to_owned(),
        },
        CalendarRsvpScope::All,
    ];
    let answers = [
        (AttendeeResponseStatus::Accepted, "accepted"),
        (AttendeeResponseStatus::Declined, "declined"),
    ];
    for master in absent_masters() {
        for (response, wire_response) in answers {
            for scope in &scopes {
                let held = occurrence(FIRST, 15, "needsAction");
                let (server, client) =
                    guest_calendar(master.clone(), vec![held.clone()], Vec::new()).await;
                // The answer lands (both Accepted and Declined stay confirmed
                // on Google), so the PATCH and re-read return it.
                let mut answered = held;
                answered["attendees"][1]["responseStatus"] = serde_json::json!(wire_response);
                Mock::given(method("PATCH"))
                    .and(path(format!("{EVENTS}/{FIRST}")))
                    .respond_with(ResponseTemplate::new(200).set_body_json(answered.clone()))
                    .with_priority(1)
                    .mount(&server)
                    .await;
                Mock::given(method("GET"))
                    .and(path(EVENTS))
                    .and(query_param("iCalUID", ICAL_UID))
                    .respond_with(listing(vec![answered]))
                    .with_priority(1)
                    .mount(&server)
                    .await;

                let outcome = client
                    .rsvp_event(
                        "token",
                        &target(),
                        SERIES,
                        Some(FIRST),
                        &ActorInboxes::sole(GUEST),
                        response,
                        scope,
                    )
                    .await
                    .unwrap();

                assert_eq!(patched_ids(&server).await, [FIRST], "{scope:?}");
                let patch_body: serde_json::Value = server
                    .received_requests()
                    .await
                    .unwrap()
                    .into_iter()
                    .find(|request| request.method.as_str() == "PATCH")
                    .unwrap()
                    .body_json()
                    .unwrap();
                assert_eq!(patch_body["attendeesOmitted"], serde_json::json!(true));
                assert_eq!(
                    patch_body["attendees"][0]["responseStatus"],
                    serde_json::json!(wire_response)
                );
                let ProviderRsvpOutcome::Applied(upsert) = outcome else {
                    panic!("the answer should keep the guest's copy ({scope:?})");
                };
                assert_eq!(upsert.source.details().provider_event_id, FIRST);
                let guest = upsert
                    .event
                    .attendees
                    .iter()
                    .find(|attendee| attendee.email == GUEST)
                    .unwrap();
                assert_eq!(guest.response_status, response);
            }
        }
    }
}

#[tokio::test]
async fn refreshing_a_cancelled_stand_in_keeps_a_surviving_occurrence() {
    let (server, client) = guest_calendar(
        master_not_found(),
        vec![
            occurrence(SECOND, 22, "needsAction"),
            ical_uid_listing_tombstone(FIRST, 15),
        ],
        Vec::new(),
    )
    .await;
    // Google answers GET on the uninvited stand-in with 200 status="cancelled"
    // carrying both recurringEventId and iCalUID.
    Mock::given(method("GET"))
        .and(path(format!("{EVENTS}/{FIRST}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(tombstone(
            FIRST,
            15,
            Some(ICAL_UID),
        )))
        .with_priority(1)
        .mount(&server)
        .await;

    let refreshed = client
        .refresh_event("token", &target(), FIRST)
        .await
        .unwrap()
        .expect("the surviving occurrence should take over as stand-in");

    assert_eq!(refreshed.source.details().provider_event_id, SECOND);
    assert_eq!(refreshed.occurrences.len(), 1);
}

#[tokio::test]
async fn rsvp_to_a_cancelled_occurrence_reports_gone_not_not_attendee() {
    let (server, client) = guest_calendar(
        master_not_found(),
        vec![occurrence(FIRST, 15, "needsAction")],
        Vec::new(),
    )
    .await;
    // The occurrence was uninvited between listing and patch: GET returns
    // Google's 200 cancelled tombstone (no attendees), and iCalUID listing now
    // returns only the stripped tombstone.
    Mock::given(method("GET"))
        .and(path(format!("{EVENTS}/{FIRST}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(tombstone(
            FIRST,
            15,
            Some(ICAL_UID),
        )))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(EVENTS))
        .and(query_param("iCalUID", ICAL_UID))
        .respond_with(listing(vec![occurrence(FIRST, 15, "needsAction")]))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(EVENTS))
        .and(query_param("iCalUID", ICAL_UID))
        .respond_with(listing(vec![ical_uid_listing_tombstone(FIRST, 15)]))
        .with_priority(2)
        .mount(&server)
        .await;

    let outcome = client
        .rsvp_event(
            "token",
            &target(),
            SERIES,
            Some(FIRST),
            &ActorInboxes::sole(GUEST),
            AttendeeResponseStatus::Accepted,
            &CalendarRsvpScope::All,
        )
        .await
        .unwrap();

    assert!(patched_ids(&server).await.is_empty());
    assert!(matches!(outcome, ProviderRsvpOutcome::Gone));
}

#[tokio::test]
async fn a_transient_error_on_a_second_held_occurrence_after_a_write_is_not_retryable() {
    let (server, client) = guest_calendar(
        master_not_found(),
        vec![
            occurrence(FIRST, 15, "needsAction"),
            occurrence(SECOND, 22, "needsAction"),
        ],
        Vec::new(),
    )
    .await;
    Mock::given(method("PATCH"))
        .and(path(format!("{EVENTS}/{SECOND}")))
        .respond_with(ResponseTemplate::new(503).set_body_string("backend error"))
        .with_priority(1)
        .mount(&server)
        .await;

    let Err(error) = client
        .rsvp_event(
            "token",
            &target(),
            SERIES,
            Some(FIRST),
            &ActorInboxes::sole(GUEST),
            AttendeeResponseStatus::Accepted,
            &CalendarRsvpScope::All,
        )
        .await
    else {
        panic!("second occurrence patch failure should return an error");
    };

    assert_eq!(patched_ids(&server).await, [FIRST, SECOND]);
    assert_eq!(error.kind(), CalendarProviderErrorKind::Permanent);
}

#[tokio::test]
async fn an_answer_for_a_held_occurrence_moved_outside_the_window_stays_applied() {
    let mut moved = occurrence(FIRST, 15, "needsAction");
    moved["start"] =
        serde_json::json!({"dateTime": "2026-11-15T15:00:00-05:00", "timeZone": "UTC"});
    moved["end"] = serde_json::json!({"dateTime": "2026-11-15T15:30:00-05:00", "timeZone": "UTC"});
    let mut answered = moved.clone();
    answered["attendees"][1]["responseStatus"] = serde_json::json!("accepted");

    let (server, client) = guest_calendar(master_not_found(), vec![moved], Vec::new()).await;
    Mock::given(method("GET"))
        .and(path(EVENTS))
        .and(query_param("iCalUID", ICAL_UID))
        .respond_with(listing(vec![answered]))
        .with_priority(1)
        .mount(&server)
        .await;

    let outcome = client
        .rsvp_event(
            "token",
            &target(),
            SERIES,
            Some(FIRST),
            &ActorInboxes::sole(GUEST),
            AttendeeResponseStatus::Accepted,
            &CalendarRsvpScope::ThisEvent {
                recurrence_id: "2026-12-15T20:00:00+00:00".to_owned(),
            },
        )
        .await
        .unwrap();

    assert_eq!(patched_ids(&server).await, [FIRST]);
    let ProviderRsvpOutcome::Applied(upsert) = outcome else {
        panic!("a landed RSVP on a moved live occurrence must not report Gone");
    };
    assert_eq!(upsert.source.details().provider_event_id, FIRST);
    assert!(upsert.occurrences.is_empty());
    let guest = upsert
        .event
        .attendees
        .iter()
        .find(|attendee| attendee.email == GUEST)
        .unwrap();
    assert_eq!(guest.response_status, AttendeeResponseStatus::Accepted);
}

#[tokio::test]
async fn an_answer_for_an_occurrence_the_guest_does_not_hold_writes_nothing() {
    let (server, client) = guest_calendar(
        ResponseTemplate::new(404),
        vec![occurrence(FIRST, 15, "needsAction")],
        Vec::new(),
    )
    .await;

    let outcome = client
        .rsvp_event(
            "token",
            &target(),
            SERIES,
            Some(FIRST),
            &ActorInboxes::sole(GUEST),
            AttendeeResponseStatus::Declined,
            &CalendarRsvpScope::ThisEvent {
                recurrence_id: "2026-12-29T20:00:00+00:00".to_owned(),
            },
        )
        .await
        .unwrap();

    assert!(patched_ids(&server).await.is_empty());
    assert!(
        matches!(outcome, ProviderRsvpOutcome::Applied(_)),
        "the occurrence the guest does hold stays"
    );
}

#[tokio::test]
async fn a_stand_in_whose_series_the_calendar_holds_answers_the_series() {
    let master = serde_json::json!({
        "id": SERIES,
        "iCalUID": ICAL_UID,
        "status": "confirmed",
        "summary": "Weekly sync",
        "recurrence": ["RRULE:FREQ=WEEKLY"],
        "start": {"dateTime": "2026-11-01T20:00:00Z"},
        "end": {"dateTime": "2026-11-01T21:00:00Z"},
        "attendees": [{"email": GUEST, "self": true, "responseStatus": "needsAction"}]
    });
    let (server, client) = guest_calendar(
        ResponseTemplate::new(200).set_body_json(master.clone()),
        Vec::new(),
        Vec::new(),
    )
    .await;
    Mock::given(method("PATCH"))
        .and(path(format!("{EVENTS}/{SERIES}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(master))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{EVENTS}/{SERIES}/instances")))
        .respond_with(listing(Vec::new()))
        .mount(&server)
        .await;

    client
        .rsvp_event(
            "token",
            &target(),
            SERIES,
            Some(FIRST),
            &ActorInboxes::sole(GUEST),
            AttendeeResponseStatus::Accepted,
            &CalendarRsvpScope::All,
        )
        .await
        .unwrap();

    assert_eq!(patched_ids(&server).await, [SERIES]);
}
