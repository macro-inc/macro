use std::sync::{Arc, Mutex};

use async_graphql::{EmptySubscription, Schema};
use chrono::{NaiveDate, TimeZone, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde_json::Value;
use uuid::Uuid;
use {
    calendar_events_core::changes::CalendarChangeQueryService,
    calendar_events_core::changes::CalendarChangesPage,
    calendar_events_core::changes::CalendarEventChange,
    calendar_events_core::changes::CalendarWatermark,
    calendar_events_core::changes::EventOccurrence,
    calendar_events_core::meeting_links::MacroCallEventError,
    calendar_events_core::meeting_links::MeetingLinkError,
    calendar_events_core::models::AttendeeResponseStatus,
    calendar_events_core::models::CalendarAttendeeInput,
    calendar_events_core::models::CalendarEvent, calendar_events_core::models::CalendarEventDraft,
    calendar_events_core::models::CalendarEventPatch,
    calendar_events_core::models::ConferenceChange, calendar_events_core::models::EventTime,
    calendar_events_core::models::EventVisibility,
    calendar_events_core::models::OutOfOfficeAutoDeclineMode,
    calendar_events_core::models::VisibleCalendar,
    calendar_events_core::ports::CalendarDeletionScope,
    calendar_events_core::ports::CalendarMacroCallService,
    calendar_events_core::ports::CalendarMutationError,
    calendar_events_core::ports::CalendarMutationService,
    calendar_events_core::ports::CalendarRsvpScope,
    calendar_events_core::ports::CalendarUpdateScope,
};

use super::CalendarMutationRoot;
use crate::{
    CalendarGraphqlMutationContext, GraphqlCalendarQuery,
    test_fixtures::{EVENT_ID, LINK_ID, series_event, timed_listing},
};

const VIEWER: &str = "macro|viewer@example.com";

#[derive(Debug, PartialEq)]
enum Call {
    Create(Option<Uuid>, Option<Uuid>, CalendarEventDraft),
    CreateWithMeeting(Option<Uuid>, Option<Uuid>, CalendarEventDraft),
    Update(Uuid, Option<Uuid>, CalendarEventPatch, CalendarUpdateScope),
    Delete(Uuid, Option<Uuid>, CalendarDeletionScope),
    Rsvp(
        Uuid,
        Option<Uuid>,
        AttendeeResponseStatus,
        CalendarRsvpScope,
        Option<String>,
    ),
    Invite(
        Uuid,
        Option<Uuid>,
        Vec<CalendarAttendeeInput>,
        CalendarUpdateScope,
    ),
    SetColor(Uuid, Option<String>),
}

#[derive(Default)]
struct FakeMutations {
    calls: Mutex<Vec<(String, Call)>>,
    failure: Mutex<Option<CalendarMutationError>>,
    /// Fails the next Macro call before any calendar write.
    meeting_failure: Mutex<Option<MeetingLinkError>>,
}

impl FakeMutations {
    fn record(&self, viewer: &str, call: Call) -> Result<(), CalendarMutationError> {
        self.calls.lock().unwrap().push((viewer.to_owned(), call));
        match self.failure.lock().unwrap().take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

impl CalendarMutationService for FakeMutations {
    async fn create_event(
        &self,
        requester_id: &str,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.record(
            requester_id,
            Call::Create(email_link_id, calendar_id, draft),
        )?;
        Ok(series_event())
    }

    async fn list_visible_calendars(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<VisibleCalendar>, CalendarMutationError> {
        unreachable!("calendars are read through the query fields")
    }

    async fn set_calendar_color(
        &self,
        requester_id: &str,
        calendar_id: Uuid,
        color: Option<calendar_events_core::calendar_color::CalendarColor>,
    ) -> Result<(), CalendarMutationError> {
        self.record(
            requester_id,
            Call::SetColor(calendar_id, color.map(|color| color.to_string())),
        )
    }

    async fn update_event(
        &self,
        requester_id: &str,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        patch: CalendarEventPatch,
        scope: CalendarUpdateScope,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.record(
            requester_id,
            Call::Update(event_id, calendar_id, patch, scope),
        )?;
        Ok(series_event())
    }

    async fn delete_event(
        &self,
        requester_id: &str,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        scope: CalendarDeletionScope,
    ) -> Result<(), CalendarMutationError> {
        self.record(requester_id, Call::Delete(event_id, calendar_id, scope))
    }

    async fn respond_to_event(
        &self,
        requester_id: &str,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        response: AttendeeResponseStatus,
        scope: CalendarRsvpScope,
        responding_email: Option<String>,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.record(
            requester_id,
            Call::Rsvp(event_id, calendar_id, response, scope, responding_email),
        )?;
        Ok(series_event())
    }

    async fn invite_guests(
        &self,
        requester_id: &str,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        guests: Vec<CalendarAttendeeInput>,
        scope: CalendarUpdateScope,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.record(
            requester_id,
            Call::Invite(event_id, calendar_id, guests, scope),
        )?;
        Ok(series_event())
    }

    async fn copy_shared_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        unreachable!("GraphQL has no copy mutation")
    }

    async fn respond_to_join_request(
        &self,
        _requester_id: &str,
        _request_id: Uuid,
        _accept: bool,
    ) -> Result<calendar_events_core::join_requests::CalendarJoinRequest, CalendarMutationError>
    {
        unreachable!("GraphQL has no join requests")
    }

    async fn disconnect_calendar(
        &self,
        _requester_id: &str,
        _email_link_id: Uuid,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("disconnecting a calendar is not a GraphQL mutation")
    }
}

impl CalendarMacroCallService for FakeMutations {
    async fn create_event_with_macro_call(
        &self,
        requester_id: &str,
        email_link_id: Option<Uuid>,
        calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> Result<CalendarEvent, MacroCallEventError> {
        if let Some(error) = self.meeting_failure.lock().unwrap().take() {
            return Err(error.into());
        }
        self.record(
            requester_id,
            Call::CreateWithMeeting(email_link_id, calendar_id, draft),
        )?;
        Ok(series_event())
    }

    async fn update_event_with_macro_call(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _patch: CalendarEventPatch,
        _scope: CalendarUpdateScope,
    ) -> Result<CalendarEvent, MacroCallEventError> {
        unreachable!("GraphQL updates carry no Macro call")
    }
}

#[derive(Default)]
struct FakeCommitted {
    change: Option<CalendarEventChange>,
    /// Answers for successive reads, before falling back to `change`.
    sequence: Mutex<std::collections::VecDeque<Option<CalendarEventChange>>>,
    fail: bool,
    reads: Mutex<Vec<(String, Uuid)>>,
    /// The calendar a color write is answered with.
    calendar: Option<VisibleCalendar>,
}

impl CalendarChangeQueryService for FakeCommitted {
    async fn current_watermark(&self, _viewer: &str) -> Result<CalendarWatermark, Report> {
        unreachable!("mutations read no watermark")
    }

    async fn changes_since(
        &self,
        _viewer: &str,
        _since: CalendarWatermark,
    ) -> Result<CalendarChangesPage, Report> {
        unreachable!("mutations read no change pages")
    }

    async fn event_change(
        &self,
        viewer: &str,
        event_id: calendar_event_id::CalendarEventId,
    ) -> Result<Option<CalendarEventChange>, Report> {
        self.reads
            .lock()
            .unwrap()
            .push((viewer.to_owned(), event_id.into_uuid()));
        if self.fail {
            return Err(rootcause::report!("replica db-3 unreachable").into());
        }
        Ok(self
            .sequence
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| self.change.clone()))
    }

    async fn calendar(
        &self,
        viewer: &str,
        calendar_id: Uuid,
    ) -> Result<Option<VisibleCalendar>, Report> {
        self.reads
            .lock()
            .unwrap()
            .push((viewer.to_owned(), calendar_id));
        Ok(self.calendar.clone())
    }
}

fn committed_change() -> CalendarEventChange {
    change_on(6)
}

fn change_on(day: u32) -> CalendarEventChange {
    let listing = timed_listing(day);
    CalendarEventChange {
        event: listing.event,
        link_id: LINK_ID,
        occurrences: vec![EventOccurrence {
            occurrence: listing.occurrence,
            exception: listing.exception,
        }],
    }
}

async fn execute(
    mutations: Arc<FakeMutations>,
    committed: Arc<FakeCommitted>,
    query: &str,
    authenticated: bool,
) -> async_graphql::Response {
    let schema = Schema::build(
        GraphqlCalendarQuery::new(MacroUserIdStr::parse_from_str(VIEWER).unwrap()),
        CalendarMutationRoot,
        EmptySubscription,
    )
    .data(CalendarGraphqlMutationContext::new(mutations, committed))
    .finish();
    let request = async_graphql::Request::new(query);
    let request = if authenticated {
        request.data(MacroUserIdStr::parse_from_str(VIEWER).unwrap())
    } else {
        request
    };
    schema.execute(request).await
}

fn error_extensions(response: &async_graphql::Response) -> (String, Value, Value) {
    let error = &response.errors[0];
    let extensions = error.extensions.as_ref().expect("extensions");
    (
        error.message.clone(),
        extensions.get("code").unwrap().clone().into_json().unwrap(),
        extensions
            .get("retryable")
            .map(|value| value.clone().into_json().unwrap())
            .unwrap_or(Value::Null),
    )
}

const PAYLOAD: &str =
    "event { id linkId title } occurrences { id eventId event { id } } deletedEventId";

#[tokio::test]
async fn create_maps_the_input_and_answers_with_the_committed_event() {
    let mutations = Arc::new(FakeMutations::default());
    let committed = Arc::new(FakeCommitted {
        change: Some(committed_change()),
        ..Default::default()
    });
    let calendar = Uuid::from_u128(0xca);
    let key = Uuid::from_u128(0x1d);

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r#"mutation {{ createCalendarEvent(input: {{
                idempotencyKey: "{key}", calendarId: "{calendar}", title: "Lunch",
                time: {{ allDay: {{ startDate: "2026-10-06", endDate: "2026-10-07" }} }},
                attendees: [{{ email: "guest@example.com" }}],
                visibility: PRIVATE, conference: NONE,
                reminders: {{ useDefault: false, overrides: [{{ method: "popup", minutes: 10 }}] }},
                outOfOffice: {{ declineMessage: "away" }}
            }}) {{ {PAYLOAD} }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let payload = &data["createCalendarEvent"];
    assert_eq!(payload["event"]["id"], EVENT_ID.to_string());
    assert_eq!(payload["event"]["linkId"], LINK_ID.to_string());
    assert_eq!(
        payload["occurrences"][0]["event"]["id"],
        EVENT_ID.to_string()
    );
    assert_eq!(payload["deletedEventId"], Value::Null);

    let calls = mutations.calls.lock().unwrap();
    let (viewer, Call::Create(email_link_id, calendar_id, draft)) = &calls[0] else {
        panic!("expected a create, got {calls:?}");
    };
    assert_eq!(viewer, VIEWER);
    assert_eq!(*email_link_id, None);
    assert_eq!(*calendar_id, Some(calendar));
    assert_eq!(draft.idempotency_key, Some(key));
    assert_eq!(
        draft.time,
        EventTime::AllDay {
            start_date: NaiveDate::from_ymd_opt(2026, 10, 6).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 10, 7).unwrap(),
        }
    );
    assert!(!draft.attendees[0].is_optional);
    assert_eq!(draft.attendees[0].response_status, None);
    assert_eq!(draft.visibility, Some(EventVisibility::Private));
    assert_eq!(draft.conference, Some(ConferenceChange::Removed));
    let reminders = draft.reminders.as_ref().unwrap();
    assert!(!reminders.use_default);
    assert_eq!(reminders.overrides[0].minutes, 10);
    let out_of_office = draft.out_of_office.as_ref().unwrap();
    assert_eq!(
        out_of_office.auto_decline_mode,
        OutOfOfficeAutoDeclineMode::DeclineNone
    );
    assert_eq!(
        *committed.reads.lock().unwrap(),
        vec![(VIEWER.to_owned(), EVENT_ID)]
    );
}

#[tokio::test]
async fn create_and_update_forward_conference_changes_without_losing_calendar_selection() {
    let calendar = Uuid::from_u128(0xca);
    let cases = [
        (
            "conference: MICROSOFT_TEAMS",
            Some(ConferenceChange::MicrosoftTeams),
        ),
        (
            "conference: GOOGLE_MEET",
            Some(ConferenceChange::GoogleMeet),
        ),
        ("conference: NONE", Some(ConferenceChange::Removed)),
        ("conference: null", None),
        ("", None),
    ];
    for (conference, expected) in cases {
        let mutations = Arc::new(FakeMutations::default());
        let committed = Arc::new(FakeCommitted {
            change: Some(committed_change()),
            ..Default::default()
        });
        let response = execute(
            Arc::clone(&mutations),
            committed,
            &format!(r#"mutation {{
                createCalendarEvent(input: {{
                    calendarId: "{calendar}", emailLinkId: "{LINK_ID}", title: "Meeting",
                    time: {{ timed: {{ startsAt: "2026-10-06T15:00:00Z", endsAt: "2026-10-06T15:30:00Z" }} }},
                    {conference}
                }}) {{ event {{ id }} }}
                updateCalendarEvent(input: {{
                    eventId: "{EVENT_ID}", calendarId: "{calendar}", {conference}
                }}) {{ event {{ id }} }}
            }}"#),
            true,
        ).await;

        assert!(
            response.errors.is_empty(),
            "{conference}: {:?}",
            response.errors
        );
        let calls = mutations.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        let (viewer, Call::Create(link_id, calendar_id, draft)) = &calls[0] else {
            panic!("expected a create");
        };
        assert_eq!(viewer, VIEWER);
        assert_eq!(*link_id, Some(LINK_ID));
        assert_eq!(*calendar_id, Some(calendar));
        assert_eq!(draft.conference, expected);
        let (viewer, Call::Update(event_id, calendar_id, patch, scope)) = &calls[1] else {
            panic!("expected an update");
        };
        assert_eq!(viewer, VIEWER);
        assert_eq!(*event_id, EVENT_ID);
        assert_eq!(*calendar_id, Some(calendar));
        assert_eq!(*scope, CalendarUpdateScope::All);
        assert_eq!(patch.conference, expected);
    }
}

#[tokio::test]
async fn create_with_a_macro_call_mints_the_meeting_before_the_calendar_write() {
    let mutations = Arc::new(FakeMutations::default());
    let committed = Arc::new(FakeCommitted {
        change: Some(committed_change()),
        ..Default::default()
    });
    let calendar = Uuid::from_u128(0xca);

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r#"mutation {{ createCalendarEvent(input: {{
                calendarId: "{calendar}", title: "Lunch", macroCall: true,
                time: {{ allDay: {{ startDate: "2026-10-06", endDate: "2026-10-07" }} }}
            }}) {{ {PAYLOAD} }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["createCalendarEvent"]["event"]["id"],
        EVENT_ID.to_string()
    );
    let calls = mutations.calls.lock().unwrap();
    let (viewer, Call::CreateWithMeeting(email_link_id, calendar_id, draft)) = &calls[0] else {
        panic!("expected a create carrying a Macro call, got {calls:?}");
    };
    assert_eq!(viewer, VIEWER);
    assert_eq!(*email_link_id, None);
    assert_eq!(*calendar_id, Some(calendar));
    assert_eq!(draft.title, "Lunch");
    assert_eq!(draft.conference, None);
    assert_eq!(
        *committed.reads.lock().unwrap(),
        vec![(VIEWER.to_owned(), EVENT_ID)]
    );
}

#[tokio::test]
async fn a_macro_call_that_cannot_be_minted_fails_the_create_as_retryable() {
    let mutations = Arc::new(FakeMutations {
        meeting_failure: Mutex::new(Some(MeetingLinkError::Failed(
            "call service at 10.0.0.9 returned 502".to_string(),
        ))),
        ..Default::default()
    });
    let committed = Arc::new(FakeCommitted::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r#"mutation {{ createCalendarEvent(input: {{
                title: "Lunch", macroCall: true,
                time: {{ allDay: {{ startDate: "2026-10-06", endDate: "2026-10-07" }} }}
            }}) {{ {PAYLOAD} }} }}"#
        ),
        true,
    )
    .await;

    let (message, code, retryable) = error_extensions(&response);
    assert_eq!(code, Value::from("macro_call_failed"));
    assert_eq!(retryable, Value::Bool(true));
    assert!(!message.contains("10.0.0.9"), "{message}");
    assert!(mutations.calls.lock().unwrap().is_empty());
    assert!(committed.reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_calendar_failure_behind_a_macro_call_keeps_its_own_code() {
    let mutations = Arc::new(FakeMutations {
        failure: Mutex::new(Some(CalendarMutationError::NoWritableCalendar)),
        ..Default::default()
    });
    let committed = Arc::new(FakeCommitted::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r#"mutation {{ createCalendarEvent(input: {{
                title: "Lunch", macroCall: true,
                time: {{ allDay: {{ startDate: "2026-10-06", endDate: "2026-10-07" }} }}
            }}) {{ {PAYLOAD} }} }}"#
        ),
        true,
    )
    .await;

    let (_, code, retryable) = error_extensions(&response);
    assert_eq!(code, Value::from("no_writable_calendar"));
    assert_eq!(retryable, Value::Bool(false));
    assert!(committed.reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn update_scopes_resolve_like_the_rest_endpoint() {
    let start = Utc.with_ymd_and_hms(2026, 10, 6, 15, 0, 0).unwrap();
    let cases: [(&str, Result<CalendarUpdateScope, &str>); 5] = [
        ("", Ok(CalendarUpdateScope::All)),
        ("scope: ALL", Ok(CalendarUpdateScope::All)),
        (
            r#"recurrenceId: "r1""#,
            Ok(CalendarUpdateScope::ThisEvent {
                recurrence_id: "r1".to_owned(),
            }),
        ),
        (
            r#"scope: THIS_EVENT, recurrenceId: "r1""#,
            Ok(CalendarUpdateScope::ThisEvent {
                recurrence_id: "r1".to_owned(),
            }),
        ),
        (
            "scope: THIS_EVENT",
            Err("a this-event update requires recurrenceId"),
        ),
    ];
    for (scope, expected) in cases {
        let mutations = Arc::new(FakeMutations::default());
        let response = execute(
            Arc::clone(&mutations),
            Arc::new(FakeCommitted::default()),
            &format!(
                r#"mutation {{ updateCalendarEvent(input: {{
                    eventId: "{EVENT_ID}", title: "Renamed",
                    time: {{ timed: {{ startsAt: "{}", endsAt: "{}" }} }}
                    {}{scope}
                }}) {{ deletedEventId }} }}"#,
                start.to_rfc3339(),
                (start + chrono::Duration::hours(1)).to_rfc3339(),
                if scope.is_empty() { "" } else { ", " },
            ),
            true,
        )
        .await;
        match expected {
            Ok(expected_scope) => {
                assert!(response.errors.is_empty(), "{scope}: {:?}", response.errors);
                let calls = mutations.calls.lock().unwrap();
                let (_, Call::Update(event_id, _, patch, scope)) = &calls[0] else {
                    panic!("expected an update");
                };
                assert_eq!(*event_id, EVENT_ID);
                assert_eq!(patch.title.as_deref(), Some("Renamed"));
                assert_eq!(*scope, expected_scope);
            }
            Err(message) => {
                assert_eq!(
                    error_extensions(&response),
                    (
                        message.to_owned(),
                        Value::from("invalid_input"),
                        Value::Bool(false)
                    )
                );
                assert!(mutations.calls.lock().unwrap().is_empty());
            }
        }
    }
}

#[tokio::test]
async fn an_update_with_a_series_scope_and_an_occurrence_is_rejected() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ updateCalendarEvent(input: {{
                eventId: "{EVENT_ID}", scope: ALL, recurrenceId: "r1"
            }}) {{ deletedEventId }} }}"#
        ),
        true,
    )
    .await;

    assert_eq!(error_extensions(&response).1, Value::from("invalid_input"));
    assert!(mutations.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn deleting_the_last_occurrence_reports_the_event_gone() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{ eventId: "{EVENT_ID}" }}) {{ {PAYLOAD} }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let payload = &data["deleteCalendarEvent"];
    assert_eq!(payload["event"], Value::Null);
    assert_eq!(payload["occurrences"], Value::Array(Vec::new()));
    assert_eq!(payload["deletedEventId"], EVENT_ID.to_string());
    assert_eq!(
        mutations.calls.lock().unwrap()[0].1,
        Call::Delete(EVENT_ID, None, CalendarDeletionScope::All)
    );
}

#[tokio::test]
async fn a_scoped_deletion_needs_its_occurrence() {
    let mutations = Arc::new(FakeMutations::default());

    let missing = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{
                eventId: "{EVENT_ID}", scope: THIS_AND_FOLLOWING
            }}) {{ deletedEventId }} }}"#
        ),
        true,
    )
    .await;
    let scoped = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted {
            change: Some(committed_change()),
            ..Default::default()
        }),
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{
                eventId: "{EVENT_ID}", scope: THIS_AND_FOLLOWING, recurrenceId: "r2"
            }}) {{ event {{ id }} occurrences {{ id }} }} }}"#
        ),
        true,
    )
    .await;

    assert_eq!(
        error_extensions(&missing).0,
        "a this-and-following deletion requires recurrenceId"
    );
    assert!(scoped.errors.is_empty(), "{:?}", scoped.errors);
    assert_eq!(
        mutations.calls.lock().unwrap()[0].1,
        Call::Delete(
            EVENT_ID,
            None,
            CalendarDeletionScope::ThisAndFollowing {
                recurrence_id: "r2".to_owned()
            }
        )
    );
}

#[tokio::test]
async fn an_rsvp_maps_its_response_and_ignores_an_occurrence_on_a_series_scope() {
    let mutations = Arc::new(FakeMutations::default());
    let calendar = Uuid::from_u128(0xca);

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted {
            change: Some(committed_change()),
            ..Default::default()
        }),
        &format!(
            r#"mutation {{ respondToCalendarEvent(input: {{
                eventId: "{EVENT_ID}", calendarId: "{calendar}", response: DECLINED,
                scope: ALL, recurrenceId: "r1", respondingEmail: "viewer@example.com"
            }}) {{ event {{ id }} }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        mutations.calls.lock().unwrap()[0].1,
        Call::Rsvp(
            EVENT_ID,
            Some(calendar),
            AttendeeResponseStatus::Declined,
            CalendarRsvpScope::All,
            Some("viewer@example.com".to_owned()),
        )
    );
}

#[tokio::test]
async fn an_invite_maps_its_guests_and_needs_an_occurrence_for_this_event() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted {
            change: Some(committed_change()),
            ..Default::default()
        }),
        &format!(
            r#"mutation {{ inviteCalendarEventGuests(input: {{
                eventId: "{EVENT_ID}", scope: THIS_EVENT, recurrenceId: "r1",
                guests: [{{ email: "ada@example.com" }}, {{ email: "bo@example.com", optional: true }}]
            }}) {{ event {{ id }} }} }}"#
        ),
        true,
    )
    .await;
    let unscoped = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ inviteCalendarEventGuests(input: {{
                eventId: "{EVENT_ID}", scope: THIS_EVENT, guests: [{{ email: "ada@example.com" }}]
            }}) {{ event {{ id }} }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        mutations.calls.lock().unwrap().as_slice(),
        [(
            VIEWER.to_owned(),
            Call::Invite(
                EVENT_ID,
                None,
                vec![
                    CalendarAttendeeInput {
                        email: "ada@example.com".to_owned(),
                        is_optional: false,
                        response_status: None,
                    },
                    CalendarAttendeeInput {
                        email: "bo@example.com".to_owned(),
                        is_optional: true,
                        response_status: None,
                    },
                ],
                CalendarUpdateScope::ThisEvent {
                    recurrence_id: "r1".to_owned()
                },
            )
        )]
    );
    assert_eq!(error_extensions(&unscoped).1, Value::from("invalid_input"));
}

#[tokio::test]
async fn every_failure_carries_its_rest_code_and_hides_provider_details() {
    let cases = [
        (CalendarMutationError::NotFound, "not_found", false),
        (
            CalendarMutationError::OccurrenceNotFound,
            "occurrence_not_found",
            false,
        ),
        (CalendarMutationError::ReadOnly, "read_only", false),
        (
            CalendarMutationError::NoWritableCalendar,
            "no_writable_calendar",
            false,
        ),
        (CalendarMutationError::NotAttendee, "not_attendee", false),
        (CalendarMutationError::NotOrganizer, "not_organizer", false),
        (
            CalendarMutationError::GuestsCannotInvite,
            "guests_cannot_invite",
            false,
        ),
        (
            CalendarMutationError::GuestListHidden,
            "guest_list_hidden",
            false,
        ),
        (
            CalendarMutationError::GuestsCannotModify,
            "guests_cannot_modify",
            false,
        ),
        (
            CalendarMutationError::AlreadyOnCalendar,
            "already_on_calendar",
            false,
        ),
        (
            CalendarMutationError::JoinRequestOpen,
            "join_request_open",
            false,
        ),
        (
            CalendarMutationError::InvalidInput("end before start".to_owned()),
            "invalid_input",
            false,
        ),
        (
            CalendarMutationError::ReauthRequired("token revoked at 10.0.0.4".to_owned()),
            "reauth_required",
            false,
        ),
        (
            CalendarMutationError::ProviderRejected("Bad attendee".to_owned()),
            "provider_rejected",
            false,
        ),
        (
            CalendarMutationError::Retryable("upstream 10.0.0.4 timed out".to_owned()),
            "retryable",
            true,
        ),
        (
            CalendarMutationError::PersistFailed("db 10.0.0.4 down".to_owned()),
            "persist_failed",
            false,
        ),
    ];
    for (error, code, retryable) in cases {
        let mutations = Arc::new(FakeMutations::default());
        *mutations.failure.lock().unwrap() = Some(error);

        let response = execute(
            mutations,
            Arc::new(FakeCommitted::default()),
            &format!(
                r#"mutation {{ deleteCalendarEvent(input: {{ eventId: "{EVENT_ID}" }}) {{ deletedEventId }} }}"#
            ),
            true,
        )
        .await;

        let (message, actual_code, actual_retryable) = error_extensions(&response);
        assert_eq!(actual_code, Value::from(code));
        assert_eq!(actual_retryable, Value::Bool(retryable), "{code}");
        assert!(!message.contains("10.0.0.4"), "{code}: {message}");
    }
}

#[tokio::test]
async fn a_failed_read_back_is_reported_as_lagging_persistence() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted {
            fail: true,
            ..Default::default()
        }),
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{ eventId: "{EVENT_ID}" }}) {{ deletedEventId }} }}"#
        ),
        true,
    )
    .await;

    let (message, code, retryable) = error_extensions(&response);
    assert_eq!(code, Value::from("persist_failed"));
    assert_eq!(retryable, Value::Bool(false));
    assert!(!message.contains("db-3"));
    assert_eq!(mutations.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn mutations_require_an_authenticated_viewer() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{ eventId: "{EVENT_ID}" }}) {{ deletedEventId }} }}"#
        ),
        false,
    )
    .await;

    assert_eq!(response.errors[0].message, "authentication required");
    assert!(mutations.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn malformed_times_are_invalid_input() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        r#"mutation { createCalendarEvent(input: {
            title: "Bad", time: { timed: { startsAt: "tomorrow", endsAt: "later" } }
        }) { deletedEventId } }"#,
        true,
    )
    .await;

    assert_eq!(error_extensions(&response).1, Value::from("invalid_input"));
    assert!(mutations.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn occurrences_a_write_removed_come_back_cancelled() {
    let mutations = Arc::new(FakeMutations::default());
    let committed = Arc::new(FakeCommitted {
        sequence: Mutex::new([Some(change_on(6)), Some(change_on(9))].into()),
        ..Default::default()
    });

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r#"mutation {{ updateCalendarEvent(input: {{
                eventId: "{EVENT_ID}",
                time: {{ timed: {{ startsAt: "2026-10-09T15:00:00Z", endsAt: "2026-10-09T15:30:00Z" }} }}
            }}) {{ event {{ id }} occurrences {{ id isCancelled }} deletedEventId }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["updateCalendarEvent"]["occurrences"],
        serde_json::json!([
            { "id": format!("{EVENT_ID}:2026-10-09T15:00:00+00:00"), "isCancelled": false },
            { "id": format!("{EVENT_ID}:2026-10-06T15:00:00+00:00"), "isCancelled": true },
        ])
    );
    assert_eq!(
        committed.reads.lock().unwrap().len(),
        2,
        "read before and after"
    );
}

#[tokio::test]
async fn deleting_returns_every_removed_occurrence_cancelled() {
    let committed = Arc::new(FakeCommitted {
        sequence: Mutex::new([Some(change_on(6)), None].into()),
        ..Default::default()
    });

    let response = execute(
        Arc::new(FakeMutations::default()),
        committed,
        &format!(
            r#"mutation {{ deleteCalendarEvent(input: {{ eventId: "{EVENT_ID}" }}) {{
                event {{ id }} occurrences {{ id isCancelled event {{ id }} }} deletedEventId
            }} }}"#
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let payload = &response.data.into_json().unwrap()["deleteCalendarEvent"];
    assert_eq!(payload["event"], Value::Null);
    assert_eq!(payload["deletedEventId"], EVENT_ID.to_string());
    assert_eq!(payload["occurrences"][0]["isCancelled"], true);
    assert_eq!(
        payload["occurrences"][0]["event"]["id"],
        EVENT_ID.to_string()
    );
}

#[tokio::test]
async fn set_calendar_color_stores_it_and_answers_with_the_calendar_as_the_viewer_sees_it() {
    let calendar_id = Uuid::from_u128(0xca);
    let mutations = Arc::new(FakeMutations::default());
    let committed = Arc::new(FakeCommitted {
        calendar: Some(VisibleCalendar {
            provider: calendar_events_core::models::CalendarProvider::Google,
            capabilities: calendar_events_core::models::CalendarCapabilities::google(),
            id: calendar_id,
            email_link_id: LINK_ID,
            email_address: "viewer@example.com".to_owned(),
            name: "Work".to_owned(),
            color: Some("#9fe1e7".to_owned()),
            custom_color: Some("#5c8aee".to_owned()),
            is_primary: true,
            is_writable: true,
            is_subscription: false,
            contributes_to_availability: true,
            sync_error: None,
            default_reminders: Vec::new(),
        }),
        ..Default::default()
    });

    let response = execute(
        Arc::clone(&mutations),
        Arc::clone(&committed),
        &format!(
            r##"mutation {{ setCalendarColor(input: {{ calendarId: "{calendar_id}", color: "#5C8AEE" }}) {{
                id color customColor
            }} }}"##
        ),
        true,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["setCalendarColor"],
        serde_json::json!({
            "id": calendar_id.to_string(),
            "color": "#9fe1e7",
            "customColor": "#5c8aee",
        })
    );
    assert_eq!(
        *mutations.calls.lock().unwrap(),
        vec![(
            VIEWER.to_owned(),
            Call::SetColor(calendar_id, Some("#5c8aee".to_owned()))
        )]
    );
    assert_eq!(
        *committed.reads.lock().unwrap(),
        vec![(VIEWER.to_owned(), calendar_id)]
    );
}

#[tokio::test]
async fn set_calendar_color_refuses_anything_but_a_hex_color() {
    let mutations = Arc::new(FakeMutations::default());

    let response = execute(
        Arc::clone(&mutations),
        Arc::new(FakeCommitted::default()),
        &format!(
            r#"mutation {{ setCalendarColor(input: {{ calendarId: "{}", color: "blue" }}) {{ id }} }}"#,
            Uuid::from_u128(0xca)
        ),
        true,
    )
    .await;

    let (_, code, retryable) = error_extensions(&response);
    assert_eq!(code, "invalid_input");
    assert_eq!(retryable, false);
    assert!(mutations.calls.lock().unwrap().is_empty());
}
