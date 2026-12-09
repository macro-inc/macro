//! The SDK client against the real server stack (`macro_rpc`'s server) over
//! an in-memory connection, backed by a fake calendar service: every call
//! answers over the wire what the fake answers directly, errors keep their
//! code, malformed wire requests are refused, and every unauthorized caller is
//! denied on every RPC without ever reaching the service.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use hyper_util::rt::TokioIo;
use macro_rpc::client::Idempotency;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use strum::IntoEnumIterator;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::api::{
    AttendeeResponseStatus, Booking, BookingAttendance, BookingChange, BookingInsights,
    BookingStatus, CalendarCapabilities, CalendarColor, CalendarDeletionScope, CalendarEvent,
    CalendarEventDraft, CalendarEventPatch, CalendarJoinRequest, CalendarJoinRequestStatus,
    CalendarProvider, CalendarRsvpScope, CalendarUpdateScope, ConferenceChange, CreateEventParams,
    DeleteEventParams, EventReminders, EventStatus, EventTime, EventTransparency, EventType,
    EventVisibility, GuestPolicy, InsightCounts, InsightPeriod, InsightQuery, InviteGuestsParams,
    MacroUserIdStr, Profile, RespondToEventParams, Slot, UpdateEventParams, ViewerCapabilities,
    VisibleCalendar,
};
use crate::client::{CalendarRpcClient, update_event_idempotency};
use crate::errors::{ErrorCode, ErrorResponse};
use crate::generated as proto;
use crate::generated::calendar_mutations_client::CalendarMutationsClient;
use crate::server::add_services;
use crate::service::{CalendarMutations, SchedulingAdministration};

fn acting_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|user@example.com".to_owned()).unwrap()
}

fn sample_event() -> CalendarEvent {
    let now = Utc.with_ymd_and_hms(2026, 5, 1, 12, 0, 0).unwrap();
    CalendarEvent {
        id: Uuid::now_v7(),
        owner_id: "user@example.com".to_owned(),
        ical_uid: "ical-1@example.com".to_owned(),
        calendar_id: Some(Uuid::now_v7()),
        sources: vec![],
        title: "Sync".to_owned(),
        description: None,
        location: None,
        status: EventStatus::Confirmed,
        visibility: EventVisibility::Default,
        transparency: EventTransparency::Opaque,
        event_type: EventType::Default,
        time: EventTime::Timed {
            starts_at: now,
            ends_at: Utc.with_ymd_and_hms(2026, 5, 1, 13, 0, 0).unwrap(),
            time_zone: Some("UTC".to_owned()),
        },
        recurrence_lines: vec![],
        organizer_email: Some("user@example.com".to_owned()),
        organizer_name: None,
        creator_email: None,
        creator_name: None,
        conference_url: None,
        conference_provider: None,
        sequence: 0,
        is_read_only: false,
        attendees: vec![],
        reminders: EventReminders {
            use_default: true,
            overrides: vec![],
        },
        guest_policy: GuestPolicy {
            can_modify: false,
            can_invite_others: true,
            can_see_other_guests: true,
        },
        is_snapshot: false,
        viewer_can: ViewerCapabilities {
            edit_details: true,
            invite_guests: true,
            remove_guests: true,
            set_guest_policy: true,
            rsvp: false,
            organize: true,
        },
        created_at: now,
        updated_at: now,
    }
}

fn sample_calendar() -> VisibleCalendar {
    VisibleCalendar {
        provider: CalendarProvider::Google,
        capabilities: CalendarCapabilities {
            conference_provider: None,
            remove_conference: true,
            auto_decline: true,
            email_reminders: true,
            custom_recurrence: true,
            reset_rsvp: true,
            guest_policy: true,
        },
        id: Uuid::now_v7(),
        email_link_id: Uuid::now_v7(),
        email_address: "user@example.com".to_owned(),
        name: "Primary".to_owned(),
        color: None,
        custom_color: None,
        is_primary: true,
        is_writable: true,
        is_subscription: false,
        contributes_to_availability: true,
        sync_error: None,
        default_reminders: vec![],
    }
}

fn sample_join_request() -> CalendarJoinRequest {
    CalendarJoinRequest {
        id: Uuid::now_v7(),
        event_id: Uuid::now_v7(),
        requester_id: "guest@example.com".to_owned(),
        requester_email: "guest@example.com".to_owned(),
        status: CalendarJoinRequestStatus::Accepted,
        created_at: Utc.with_ymd_and_hms(2026, 5, 1, 10, 0, 0).unwrap(),
    }
}

fn sample_profile() -> Profile {
    Profile {
        id: Uuid::now_v7(),
        name: "Personal".to_owned(),
        description: String::new(),
        schedules: vec![],
        default_schedule_id: None,
        event_types: vec![],
        revision: 1,
    }
}

fn sample_booking() -> Booking {
    Booking {
        id: Uuid::now_v7(),
        event_type_id: Uuid::now_v7(),
        title: "Intro".to_owned(),
        name: "Guest".to_owned(),
        email: "guest@example.com".to_owned(),
        starts_at: Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 6, 1, 10, 30, 0).unwrap(),
        time_zone: Tz::UTC,
        hosts: vec!["user@example.com".to_owned()],
        status: BookingStatus::Confirmed,
        attendance: BookingAttendance::Unknown,
        reschedule_count: 0,
        rescheduled_at: None,
        abandoned_at: None,
        location: String::new(),
        answers: BTreeMap::new(),
        question_labels: BTreeMap::new(),
    }
}

fn sample_insights() -> BookingInsights {
    BookingInsights {
        as_of: Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
        previous_from: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
        previous_to: NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
        current: InsightPeriod {
            counts: InsightCounts::default(),
            meeting_minutes: 0.0,
            average_minutes: 0.0,
            days: BTreeMap::new(),
            hours: vec![0; 24],
            event_counts: BTreeMap::new(),
            host_counts: BTreeMap::new(),
        },
        previous: InsightPeriod {
            counts: InsightCounts::default(),
            meeting_minutes: 0.0,
            average_minutes: 0.0,
            days: BTreeMap::new(),
            hours: vec![0; 24],
            event_counts: BTreeMap::new(),
            host_counts: BTreeMap::new(),
        },
    }
}

fn sample_slot() -> Slot {
    Slot {
        starts_at: Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 6, 2, 10, 30, 0).unwrap(),
    }
}

struct FakeCalendar {
    event: CalendarEvent,
    calendar: VisibleCalendar,
    join_request: CalendarJoinRequest,
    profile: Profile,
    booking: Booking,
    bookings_repeat: usize,
    insights: BookingInsights,
    slot: Slot,
    fail_with: Mutex<Option<ErrorResponse>>,
    calls: Mutex<Vec<&'static str>>,
}

impl FakeCalendar {
    fn new() -> Self {
        Self {
            event: sample_event(),
            calendar: sample_calendar(),
            join_request: sample_join_request(),
            profile: sample_profile(),
            booking: sample_booking(),
            bookings_repeat: 1,
            insights: sample_insights(),
            slot: sample_slot(),
            fail_with: Mutex::new(None),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn record(&self, name: &'static str) -> Result<(), ErrorResponse> {
        self.calls.lock().unwrap().push(name);
        if let Some(error) = self.fail_with.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(())
    }

    fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
}

impl CalendarMutations for FakeCalendar {
    type Error = ErrorResponse;

    async fn create_event(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _params: CreateEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.record("create_event")?;
        Ok(self.event.clone())
    }

    async fn list_visible_calendars(
        &self,
        _acting_user: MacroUserIdStr<'static>,
    ) -> Result<Vec<VisibleCalendar>, ErrorResponse> {
        self.record("list_visible_calendars")?;
        Ok(vec![self.calendar.clone()])
    }

    async fn set_calendar_color(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _calendar_id: Uuid,
        _color: Option<CalendarColor>,
    ) -> Result<(), ErrorResponse> {
        self.record("set_calendar_color")?;
        Ok(())
    }

    async fn update_event(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _params: UpdateEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.record("update_event")?;
        Ok(self.event.clone())
    }

    async fn delete_event(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _params: DeleteEventParams,
    ) -> Result<(), ErrorResponse> {
        self.record("delete_event")?;
        Ok(())
    }

    async fn respond_to_event(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _params: RespondToEventParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.record("respond_to_event")?;
        Ok(self.event.clone())
    }

    async fn invite_guests(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _params: InviteGuestsParams,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.record("invite_guests")?;
        Ok(self.event.clone())
    }

    async fn copy_shared_event(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
    ) -> Result<CalendarEvent, ErrorResponse> {
        self.record("copy_shared_event")?;
        Ok(self.event.clone())
    }

    async fn respond_to_join_request(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _request_id: Uuid,
        _accept: bool,
    ) -> Result<CalendarJoinRequest, ErrorResponse> {
        self.record("respond_to_join_request")?;
        Ok(self.join_request.clone())
    }
}

impl SchedulingAdministration for FakeCalendar {
    type Error = ErrorResponse;

    async fn get_settings(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _team_id: Option<Uuid>,
    ) -> Result<Profile, ErrorResponse> {
        self.record("get_settings")?;
        Ok(self.profile.clone())
    }

    async fn save_settings(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _team_id: Option<Uuid>,
        _profile: Profile,
    ) -> Result<Profile, ErrorResponse> {
        self.record("save_settings")?;
        Ok(self.profile.clone())
    }

    async fn list_bookings_in_range(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _team_id: Option<Uuid>,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Booking>, ErrorResponse> {
        self.record("list_bookings_in_range")?;
        Ok(vec![self.booking.clone(); self.bookings_repeat])
    }

    async fn get_booking_insights(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _team_id: Option<Uuid>,
        _query: InsightQuery,
    ) -> Result<BookingInsights, ErrorResponse> {
        self.record("get_booking_insights")?;
        Ok(self.insights.clone())
    }

    async fn change_booking(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _booking_id: Uuid,
        _change: BookingChange,
    ) -> Result<Booking, ErrorResponse> {
        self.record("change_booking")?;
        Ok(self.booking.clone())
    }

    async fn list_host_replacement_slots(
        &self,
        _acting_user: MacroUserIdStr<'static>,
        _booking_id: Uuid,
        _date: NaiveDate,
    ) -> Result<Vec<Slot>, ErrorResponse> {
        self.record("list_host_replacement_slots")?;
        Ok(vec![self.slot])
    }
}

async fn connect_as(
    fake: Arc<FakeCalendar>,
    peer: Option<&str>,
) -> (
    CalendarRpcClient,
    tonic::transport::Channel,
    CancellationToken,
) {
    let server = add_services(
        ServerBuilder::new(ServerSettings::default()),
        Arc::clone(&fake),
        fake,
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let stop = CancellationToken::new();
    let tasks = TaskTracker::new();
    let peer = peer.map(PeerIdentity::new);
    let server_stop = stop.clone();
    let server_tasks = tasks.clone();
    tokio::spawn(async move {
        server
            .serve_connection_from(server_io, peer, server_tasks, server_stop)
            .await;
    });
    let mut client_io = Some(TokioIo::new(client_io));
    let channel = tonic::transport::Endpoint::try_from("http://[::]:50051")
        .unwrap()
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take().expect("one connection");
            async move { Ok::<_, std::io::Error>(io) }
        }))
        .await
        .unwrap();
    (
        CalendarRpcClient::over_channel(channel.clone()),
        channel,
        stop,
    )
}

fn sample_create_params() -> CreateEventParams {
    CreateEventParams {
        email_link_id: None,
        calendar_id: None,
        draft: CalendarEventDraft {
            idempotency_key: None,
            title: "Meeting".to_owned(),
            description: None,
            location: None,
            time: EventTime::AllDay {
                start_date: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
                end_date: NaiveDate::from_ymd_opt(2026, 5, 2).unwrap(),
            },
            attendees: vec![],
            recurrence_lines: vec![],
            visibility: None,
            transparency: None,
            reminders: None,
            conference: None,
            out_of_office: None,
            guest_policy: None,
        },
        macro_call: false,
    }
}

fn sample_insight_query() -> InsightQuery {
    InsightQuery {
        from: NaiveDate::from_ymd_opt(2026, 5, 1).unwrap(),
        to: NaiveDate::from_ymd_opt(2026, 5, 31).unwrap(),
        time_zone: Tz::UTC,
        event_type_id: None,
        host_id: None,
    }
}

#[tokio::test]
async fn every_rpc_round_trips_for_both_allowed_callers() {
    for identity in [
        "spiffe://macro.com/prd/document-storage-service",
        "spiffe://macro.com/prd/agent-harness-service",
    ] {
        let fake = Arc::new(FakeCalendar::new());
        let (client, _, stop) = connect_as(Arc::clone(&fake), Some(identity)).await;
        let user = acting_user();

        assert_eq!(
            client
                .create_event(user.clone(), sample_create_params())
                .await
                .unwrap(),
            fake.event
        );
        assert_eq!(
            client.list_visible_calendars(user.clone()).await.unwrap(),
            vec![fake.calendar.clone()]
        );
        client
            .set_calendar_color(
                user.clone(),
                Uuid::now_v7(),
                Some(CalendarColor::parse("#112233").unwrap()),
            )
            .await
            .unwrap();
        assert_eq!(
            client
                .update_event(
                    user.clone(),
                    UpdateEventParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        patch: CalendarEventPatch {
                            title: Some("Renamed".to_owned()),
                            ..Default::default()
                        },
                        scope: CalendarUpdateScope::All,
                        macro_call: true,
                    },
                )
                .await
                .unwrap(),
            fake.event
        );
        client
            .delete_event(
                user.clone(),
                DeleteEventParams {
                    event_id: Uuid::now_v7(),
                    calendar_id: None,
                    scope: CalendarDeletionScope::All,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            client
                .respond_to_event(
                    user.clone(),
                    RespondToEventParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        response: AttendeeResponseStatus::Accepted,
                        scope: CalendarRsvpScope::All,
                        responding_email: None,
                    },
                )
                .await
                .unwrap(),
            fake.event
        );
        assert_eq!(
            client
                .invite_guests(
                    user.clone(),
                    InviteGuestsParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        guests: vec![],
                        scope: CalendarUpdateScope::All,
                    },
                )
                .await
                .unwrap(),
            fake.event
        );
        assert_eq!(
            client
                .copy_shared_event(user.clone(), Uuid::now_v7(), None)
                .await
                .unwrap(),
            fake.event
        );
        assert_eq!(
            client
                .respond_to_join_request(user.clone(), Uuid::now_v7(), true)
                .await
                .unwrap(),
            fake.join_request
        );

        assert_eq!(
            client.get_settings(user.clone(), None).await.unwrap(),
            fake.profile
        );
        assert_eq!(
            client
                .save_settings(user.clone(), None, fake.profile.clone())
                .await
                .unwrap(),
            fake.profile
        );
        assert_eq!(
            client
                .list_bookings_in_range(
                    user.clone(),
                    None,
                    Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2026, 6, 30, 0, 0, 0).unwrap(),
                )
                .await
                .unwrap(),
            vec![fake.booking.clone()]
        );
        assert_eq!(
            client
                .get_booking_insights(user.clone(), None, sample_insight_query())
                .await
                .unwrap(),
            fake.insights
        );
        assert_eq!(
            client
                .change_booking(user.clone(), Uuid::now_v7(), BookingChange::Cancel)
                .await
                .unwrap(),
            fake.booking
        );
        assert_eq!(
            client
                .list_host_replacement_slots(
                    user,
                    Uuid::now_v7(),
                    NaiveDate::from_ymd_opt(2026, 6, 2).unwrap(),
                )
                .await
                .unwrap(),
            vec![fake.slot]
        );

        assert_eq!(fake.calls().len(), 15);
        stop.cancel();
    }
}

#[tokio::test]
async fn every_error_code_round_trips_over_the_wire() {
    let fake = Arc::new(FakeCalendar::new());
    let (client, _, stop) = connect_as(
        Arc::clone(&fake),
        Some("spiffe://macro.com/prd/agent-harness-service"),
    )
    .await;
    for code in ErrorCode::iter() {
        *fake.fail_with.lock().unwrap() = Some(ErrorResponse::new(code, "detail"));
        let err = client
            .list_visible_calendars(acting_user())
            .await
            .unwrap_err();
        assert!(
            matches!(err, RpcError::Service { code: actual, .. } if actual == code),
            "expected Service({code:?}), got {err:?}"
        );
    }
    stop.cancel();
}

#[tokio::test]
async fn malformed_wire_request_returns_invalid_input_without_calling_service() {
    let fake = Arc::new(FakeCalendar::new());
    let (_, channel, stop) = connect_as(
        Arc::clone(&fake),
        Some("spiffe://macro.com/prd/document-storage-service"),
    )
    .await;
    let mut raw = CalendarMutationsClient::new(channel);
    let status = raw
        .list_visible_calendars(proto::ListVisibleCalendarsRequest {
            acting_user: String::new(),
        })
        .await
        .unwrap_err();
    let error = RpcError::<crate::CalendarErrors>::from_status(&status, false);
    assert!(matches!(
        error,
        RpcError::Service {
            code: ErrorCode::InvalidInput,
            ..
        }
    ));
    assert!(fake.calls().is_empty());
    stop.cancel();
}

#[tokio::test]
async fn unauthorized_callers_are_denied_on_every_rpc_without_reaching_service() {
    let unauthorized_identities: &[Option<&str>] = &[
        None,
        Some("spiffe://macro.com/prd/email-service"),
        Some("spiffe://macro.com/prd/authentication-service"),
        Some("spiffe://macro.com/prd/calendar-service"),
        Some("spiffe://macro.com/prd/static-file-service"),
        Some("spiffe://macro.com/prd/connection-gateway"),
        Some("spiffe://example.com/prd/agent-harness-service"),
        Some("spiffe://macro.com/staging/document-storage-service"),
    ];

    let assert_denied =
        |result: Result<(), crate::CalendarRpcError>, rpc: &str, id: Option<&str>| {
            let err = result.expect_err(&format!("{rpc} should deny {id:?}"));
            assert!(
                matches!(
                    err,
                    RpcError::Status {
                        code: tonic::Code::PermissionDenied,
                        ..
                    }
                ),
                "{rpc} for {id:?} should return bare PERMISSION_DENIED, got {err:?}"
            );
        };

    for &identity in unauthorized_identities {
        let fake = Arc::new(FakeCalendar::new());
        let (client, _, stop) = connect_as(Arc::clone(&fake), identity).await;
        let user = acting_user();

        assert_denied(
            client
                .create_event(user.clone(), sample_create_params())
                .await
                .map(|_| ()),
            "CreateEvent",
            identity,
        );
        assert_denied(
            client
                .list_visible_calendars(user.clone())
                .await
                .map(|_| ()),
            "ListVisibleCalendars",
            identity,
        );
        assert_denied(
            client
                .set_calendar_color(user.clone(), Uuid::now_v7(), None)
                .await,
            "SetCalendarColor",
            identity,
        );
        assert_denied(
            client
                .update_event(
                    user.clone(),
                    UpdateEventParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        patch: CalendarEventPatch::default(),
                        scope: CalendarUpdateScope::All,
                        macro_call: false,
                    },
                )
                .await
                .map(|_| ()),
            "UpdateEvent",
            identity,
        );
        assert_denied(
            client
                .delete_event(
                    user.clone(),
                    DeleteEventParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        scope: CalendarDeletionScope::All,
                    },
                )
                .await,
            "DeleteEvent",
            identity,
        );
        assert_denied(
            client
                .respond_to_event(
                    user.clone(),
                    RespondToEventParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        response: AttendeeResponseStatus::Accepted,
                        scope: CalendarRsvpScope::All,
                        responding_email: None,
                    },
                )
                .await
                .map(|_| ()),
            "RespondToEvent",
            identity,
        );
        assert_denied(
            client
                .invite_guests(
                    user.clone(),
                    InviteGuestsParams {
                        event_id: Uuid::now_v7(),
                        calendar_id: None,
                        guests: vec![],
                        scope: CalendarUpdateScope::All,
                    },
                )
                .await
                .map(|_| ()),
            "InviteGuests",
            identity,
        );
        assert_denied(
            client
                .copy_shared_event(user.clone(), Uuid::now_v7(), None)
                .await
                .map(|_| ()),
            "CopySharedEvent",
            identity,
        );
        assert_denied(
            client
                .respond_to_join_request(user.clone(), Uuid::now_v7(), false)
                .await
                .map(|_| ()),
            "RespondToJoinRequest",
            identity,
        );
        assert_denied(
            client.get_settings(user.clone(), None).await.map(|_| ()),
            "GetSettings",
            identity,
        );
        assert_denied(
            client
                .save_settings(user.clone(), None, fake.profile.clone())
                .await
                .map(|_| ()),
            "SaveSettings",
            identity,
        );
        assert_denied(
            client
                .list_bookings_in_range(
                    user.clone(),
                    None,
                    Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
                    Utc.with_ymd_and_hms(2026, 6, 30, 0, 0, 0).unwrap(),
                )
                .await
                .map(|_| ()),
            "ListBookingsInRange",
            identity,
        );
        assert_denied(
            client
                .get_booking_insights(user.clone(), None, sample_insight_query())
                .await
                .map(|_| ()),
            "GetBookingInsights",
            identity,
        );
        assert_denied(
            client
                .change_booking(user.clone(), Uuid::now_v7(), BookingChange::Approve)
                .await
                .map(|_| ()),
            "ChangeBooking",
            identity,
        );
        assert_denied(
            client
                .list_host_replacement_slots(
                    user,
                    Uuid::now_v7(),
                    NaiveDate::from_ymd_opt(2026, 6, 2).unwrap(),
                )
                .await
                .map(|_| ()),
            "ListHostReplacementSlots",
            identity,
        );

        assert!(
            fake.calls().is_empty(),
            "unauthorized caller {identity:?} reached inner service: {:?}",
            fake.calls()
        );
        stop.cancel();
    }
}

#[test]
fn update_event_marks_macro_call_and_conference_creation_once() {
    let base = |macro_call, conference| UpdateEventParams {
        event_id: Uuid::now_v7(),
        calendar_id: None,
        patch: CalendarEventPatch {
            conference,
            ..Default::default()
        },
        scope: CalendarUpdateScope::All,
        macro_call,
    };

    assert_eq!(
        update_event_idempotency(&base(false, None)),
        Idempotency::Idempotent
    );
    assert_eq!(
        update_event_idempotency(&base(false, Some(ConferenceChange::Removed))),
        Idempotency::Idempotent
    );
    for conference in [
        ConferenceChange::ProviderDefault,
        ConferenceChange::GoogleMeet,
        ConferenceChange::MicrosoftTeams,
    ] {
        assert_eq!(
            update_event_idempotency(&base(false, Some(conference))),
            Idempotency::Once
        );
    }
    assert_eq!(
        update_event_idempotency(&base(true, None)),
        Idempotency::Once
    );
    assert_eq!(
        update_event_idempotency(&base(true, Some(ConferenceChange::Removed))),
        Idempotency::Once
    );
}

#[tokio::test]
async fn list_bookings_in_range_rejects_oversized_response_with_typed_error() {
    let mut fake = FakeCalendar::new();
    fake.booking.answers = BTreeMap::from([(Uuid::now_v7(), "a".repeat(64 * 1024))]);
    // 260 * ~64 KiB > 16 MiB MAX_MESSAGE_BYTES.
    fake.bookings_repeat = 260;
    let fake = Arc::new(fake);
    let (client, _, stop) = connect_as(
        Arc::clone(&fake),
        Some("spiffe://macro.com/prd/document-storage-service"),
    )
    .await;

    let err = client
        .list_bookings_in_range(
            acting_user(),
            None,
            Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 6, 30, 0, 0, 0).unwrap(),
        )
        .await
        .unwrap_err();
    match err {
        RpcError::Service { code, message, .. } => {
            assert_eq!(code, ErrorCode::InvalidInput);
            assert!(
                message.contains("shorter date range"),
                "unexpected: {message}"
            );
        }
        other => panic!("expected typed InvalidInput for oversized booking list, got {other:?}"),
    }
    stop.cancel();
}
