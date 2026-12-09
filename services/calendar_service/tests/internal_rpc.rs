//! Tests for the calendar service's internal gRPC server: port defaults,
//! error mapping parity, `calendar_sync_enabled` kill switch across every RPC,
//! over-the-wire round-trip through the real `macro_rpc` server stack, and
//! caller policy enforcement.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use calendar_events_core::{
    calendar_color::CalendarColor as DomainCalendarColor,
    join_requests::{CalendarJoinRequest as DomainJoinRequest, CalendarJoinRequestStatus},
    meeting_links::{MacroCallEventError, MeetingLink, MeetingLinkError, MeetingLinkRequest},
    models::{
        AttendeeResponseStatus as DomainResponseStatus, CalendarAttendeeInput as DomainAttendee,
        CalendarCapabilities as DomainCapabilities, CalendarEvent as DomainEvent,
        CalendarEventDraft as DomainDraft, CalendarEventPatch as DomainPatch,
        CalendarProvider as DomainCalendarProvider, EventDetails,
        EventReminders as DomainReminders, EventStatus as DomainEventStatus,
        EventTime as DomainEventTime, EventTransparency as DomainTransparency,
        EventType as DomainEventType, EventVisibility as DomainVisibility,
        GuestPolicy as DomainGuestPolicy, ViewerCapabilities as DomainViewerCapabilities,
        VisibleCalendar as DomainVisibleCalendar,
    },
    ports::{
        CalendarDeletionScope as DomainDeletionScope, CalendarEventDetailsReader,
        CalendarMutationError, CalendarMutationService, CalendarRsvpScope as DomainRsvpScope,
        CalendarUpdateScope as DomainUpdateScope, MeetingLinkProvider,
    },
};
use calendar_scheduling_core::{
    administration::SchedulingAdministration as DomainSchedulingAdministration,
    insights::{
        BookingInsights as DomainInsights, InsightCounts as DomainInsightCounts,
        InsightPeriod as DomainInsightPeriod, InsightQuery as DomainInsightQuery,
    },
    management::BookingChange as DomainBookingChange,
    models::{
        Booking as DomainBooking, BookingAttendance as DomainAttendance,
        BookingStatus as DomainBookingStatus, Error as DomainSchedulingError,
        Profile as DomainProfile, Slot as DomainSlot,
    },
};
use calendar_service_rpc::api::{
    AttendeeResponseStatus, BookingChange, CalendarColor, CalendarDeletionScope,
    CalendarEventDraft, CalendarEventPatch, CalendarRsvpScope, CalendarUpdateScope,
    CreateEventParams, DeleteEventParams, EventTime, InsightQuery, InviteGuestsParams,
    MacroUserIdStr, Profile, RespondToEventParams, UpdateEventParams,
};
use calendar_service_rpc::client::CalendarRpcClient;
use calendar_service_rpc::{CalendarMutations, ErrorCode, SchedulingAdministration};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use hyper_util::rt::TokioIo;
use macro_env::Environment;
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use calendar_service::config::should_serve_internal_rpc;
use calendar_service::rpc::listen_port;
use calendar_service::rpc::mutations::{CalendarMutationsRpc, macro_call_error, mutation_error};
use calendar_service::rpc::scheduling::{SchedulingAdministrationRpc, scheduling_error};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|user@example.com".to_owned()).unwrap()
}

fn domain_event() -> DomainEvent {
    let now = Utc.with_ymd_and_hms(2026, 5, 1, 14, 0, 0).unwrap();
    DomainEvent {
        id: Uuid::now_v7(),
        owner_id: "user@example.com".to_owned(),
        ical_uid: "uid@example.com".to_owned(),
        calendar_id: Some(Uuid::now_v7()),
        sources: vec![],
        title: "Planning".to_owned(),
        description: None,
        location: None,
        status: DomainEventStatus::Confirmed,
        visibility: DomainVisibility::Default,
        transparency: DomainTransparency::Opaque,
        event_type: DomainEventType::Default,
        time: DomainEventTime::Timed {
            starts_at: now,
            ends_at: Utc.with_ymd_and_hms(2026, 5, 1, 15, 0, 0).unwrap(),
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
        reminders: DomainReminders::default(),
        guest_policy: DomainGuestPolicy::default(),
        is_snapshot: false,
        viewer_can: DomainViewerCapabilities::NONE,
        created_at: now,
        updated_at: now,
    }
}

fn domain_calendar() -> DomainVisibleCalendar {
    DomainVisibleCalendar {
        provider: DomainCalendarProvider::Google,
        capabilities: DomainCapabilities::google(),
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

fn domain_join_request() -> DomainJoinRequest {
    DomainJoinRequest {
        id: Uuid::now_v7(),
        event_id: Uuid::now_v7(),
        requester_id: "guest@example.com".to_owned(),
        requester_email: "guest@example.com".to_owned(),
        status: CalendarJoinRequestStatus::Accepted,
        created_at: Utc.with_ymd_and_hms(2026, 5, 1, 12, 0, 0).unwrap(),
    }
}

fn domain_profile() -> DomainProfile {
    DomainProfile {
        id: Uuid::now_v7(),
        name: "Host".to_owned(),
        description: String::new(),
        schedules: vec![],
        default_schedule_id: None,
        event_types: vec![],
        revision: 2,
    }
}

fn domain_booking() -> DomainBooking {
    DomainBooking {
        id: Uuid::now_v7(),
        event_type_id: Uuid::now_v7(),
        title: "Coffee".to_owned(),
        name: "Guest".to_owned(),
        email: "guest@example.com".to_owned(),
        starts_at: Utc.with_ymd_and_hms(2026, 6, 1, 9, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 6, 1, 9, 30, 0).unwrap(),
        time_zone: Tz::UTC,
        hosts: vec!["user@example.com".to_owned()],
        status: DomainBookingStatus::Confirmed,
        attendance: DomainAttendance::Unknown,
        reschedule_count: 0,
        rescheduled_at: None,
        abandoned_at: None,
        location: String::new(),
        answers: BTreeMap::new(),
        question_labels: BTreeMap::new(),
    }
}

struct FakeDomain {
    event: DomainEvent,
    calendar: DomainVisibleCalendar,
    join_request: DomainJoinRequest,
    profile: DomainProfile,
    booking: DomainBooking,
    calls: Mutex<Vec<&'static str>>,
}

impl FakeDomain {
    fn new() -> Self {
        Self {
            event: domain_event(),
            calendar: domain_calendar(),
            join_request: domain_join_request(),
            profile: domain_profile(),
            booking: domain_booking(),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn record(&self, name: &'static str) {
        self.calls.lock().unwrap().push(name);
    }

    fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
}

impl CalendarMutationService for FakeDomain {
    async fn create_event(
        &self,
        _requester_id: &str,
        _email_link_id: Option<Uuid>,
        _calendar_id: Option<Uuid>,
        mut draft: DomainDraft,
    ) -> Result<DomainEvent, CalendarMutationError> {
        self.record("create_event");
        let mut event = self.event.clone();
        event.title = draft.title;
        event.description = draft.description.take();
        event.location = draft.location.take();
        Ok(event)
    }

    async fn list_visible_calendars(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<DomainVisibleCalendar>, CalendarMutationError> {
        self.record("list_visible_calendars");
        Ok(vec![self.calendar.clone()])
    }

    async fn set_calendar_color(
        &self,
        _requester_id: &str,
        _calendar_id: Uuid,
        _color: Option<DomainCalendarColor>,
    ) -> Result<(), CalendarMutationError> {
        self.record("set_calendar_color");
        Ok(())
    }

    async fn update_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        patch: DomainPatch,
        _scope: DomainUpdateScope,
    ) -> Result<DomainEvent, CalendarMutationError> {
        self.record("update_event");
        let mut event = self.event.clone();
        if let Some(description) = patch.description {
            event.description = Some(description);
        }
        Ok(event)
    }

    async fn delete_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _scope: DomainDeletionScope,
    ) -> Result<(), CalendarMutationError> {
        self.record("delete_event");
        Ok(())
    }

    async fn respond_to_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _response: DomainResponseStatus,
        _scope: DomainRsvpScope,
        _responding_email: Option<String>,
    ) -> Result<DomainEvent, CalendarMutationError> {
        self.record("respond_to_event");
        Ok(self.event.clone())
    }

    async fn invite_guests(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _guests: Vec<DomainAttendee>,
        _scope: DomainUpdateScope,
    ) -> Result<DomainEvent, CalendarMutationError> {
        self.record("invite_guests");
        Ok(self.event.clone())
    }

    async fn copy_shared_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
    ) -> Result<DomainEvent, CalendarMutationError> {
        self.record("copy_shared_event");
        Ok(self.event.clone())
    }

    async fn respond_to_join_request(
        &self,
        _requester_id: &str,
        _request_id: Uuid,
        _accept: bool,
    ) -> Result<DomainJoinRequest, CalendarMutationError> {
        self.record("respond_to_join_request");
        Ok(self.join_request.clone())
    }

    async fn disconnect_calendar(
        &self,
        _requester_id: &str,
        _email_link_id: Uuid,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("not served by calendar_service")
    }
}

impl CalendarEventDetailsReader for FakeDomain {
    async fn details_for_update(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _scope: &DomainUpdateScope,
    ) -> Result<EventDetails, CalendarMutationError> {
        Ok(EventDetails {
            title: self.event.title.clone(),
            description: self.event.description.clone(),
            location: self.event.location.clone(),
            visibility: self.event.visibility,
            time: Some(self.event.time.clone()),
            recurrence_lines: vec![],
            has_conference: false,
        })
    }
}

impl MeetingLinkProvider for FakeDomain {
    async fn create_meeting_link(
        &self,
        _requester_id: &str,
        _request: MeetingLinkRequest,
    ) -> Result<MeetingLink, MeetingLinkError> {
        self.record("create_meeting_link");
        Ok(MeetingLink {
            id: Uuid::now_v7(),
            url: "https://macro.com/call/abc".to_owned(),
        })
    }

    async fn cancel_meeting_link(
        &self,
        _requester_id: &str,
        _meeting_id: Uuid,
    ) -> Result<(), MeetingLinkError> {
        Ok(())
    }
}

impl DomainSchedulingAdministration for FakeDomain {
    async fn settings(
        &self,
        _user: &str,
        _team: Option<Uuid>,
    ) -> Result<DomainProfile, DomainSchedulingError> {
        self.record("settings");
        Ok(self.profile.clone())
    }

    async fn save(
        &self,
        _user: &str,
        _team: Option<Uuid>,
        profile: DomainProfile,
    ) -> Result<DomainProfile, DomainSchedulingError> {
        self.record("save");
        Ok(profile)
    }

    async fn bookings_in_range(
        &self,
        _user: &str,
        _team: Option<Uuid>,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<DomainBooking>, DomainSchedulingError> {
        self.record("bookings_in_range");
        Ok(vec![self.booking.clone()])
    }

    async fn booking_insights(
        &self,
        _user: &str,
        _team: Option<Uuid>,
        _query: DomainInsightQuery,
    ) -> Result<DomainInsights, DomainSchedulingError> {
        self.record("booking_insights");
        let empty = DomainInsightPeriod {
            counts: DomainInsightCounts::default(),
            meeting_minutes: 0.0,
            average_minutes: 0.0,
            days: BTreeMap::new(),
            hours: vec![0; 24],
            event_counts: BTreeMap::new(),
            host_counts: BTreeMap::new(),
        };
        Ok(DomainInsights {
            as_of: Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
            previous_from: NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
            previous_to: NaiveDate::from_ymd_opt(2026, 4, 30).unwrap(),
            current: empty,
            previous: DomainInsightPeriod {
                counts: DomainInsightCounts::default(),
                meeting_minutes: 0.0,
                average_minutes: 0.0,
                days: BTreeMap::new(),
                hours: vec![0; 24],
                event_counts: BTreeMap::new(),
                host_counts: BTreeMap::new(),
            },
        })
    }

    async fn change_booking(
        &self,
        _user: &str,
        _id: Uuid,
        _change: DomainBookingChange,
    ) -> Result<DomainBooking, DomainSchedulingError> {
        self.record("change_booking");
        Ok(self.booking.clone())
    }

    async fn host_replacement_slots(
        &self,
        _user: &str,
        _id: Uuid,
        _date: NaiveDate,
    ) -> Result<Vec<DomainSlot>, DomainSchedulingError> {
        self.record("host_replacement_slots");
        Ok(vec![DomainSlot {
            starts_at: Utc.with_ymd_and_hms(2026, 6, 2, 10, 0, 0).unwrap(),
            ends_at: Utc.with_ymd_and_hms(2026, 6, 2, 10, 30, 0).unwrap(),
            hosts: vec!["user@example.com".to_owned()],
        }])
    }
}

async fn connect(
    domain: Arc<FakeDomain>,
    calendar_sync_enabled: bool,
    peer: Option<&str>,
) -> (CalendarRpcClient, CancellationToken) {
    let server = calendar_service_rpc::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        Arc::new(CalendarMutationsRpc::new(
            calendar_sync_enabled,
            Arc::clone(&domain),
            Arc::clone(&domain),
        )),
        Arc::new(SchedulingAdministrationRpc::new(
            calendar_sync_enabled,
            domain,
            TaskTracker::new(),
        )),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let stop = CancellationToken::new();
    let tasks = TaskTracker::new();
    let server_stop = stop.clone();
    let server_tasks = tasks.clone();
    let peer = peer.map(PeerIdentity::new);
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
    (CalendarRpcClient::over_channel(channel), stop)
}

fn sample_create(macro_call: bool) -> CreateEventParams {
    CreateEventParams {
        email_link_id: None,
        calendar_id: None,
        draft: CalendarEventDraft {
            idempotency_key: None,
            title: "Standup".to_owned(),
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
        macro_call,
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

#[test]
fn deployed_rpc_listen_port_is_8451() {
    assert_eq!(listen_port(Environment::Develop).unwrap(), 8451);
    assert_eq!(listen_port(Environment::Production).unwrap(), 8451);
}

#[test]
fn local_rpc_partial_credential_guard_fails_closed() {
    assert!(!should_serve_internal_rpc(Environment::Local, false, |_| Ok(None)).unwrap());
    for key in [
        "INTERNAL_RPC_CERTIFICATE",
        "INTERNAL_RPC_PRIVATE_KEY",
        "INTERNAL_RPC_CA_BUNDLE",
    ] {
        let error = should_serve_internal_rpc(Environment::Local, false, |candidate| {
            Ok((candidate == key).then(|| "secret-pem-body".to_owned()))
        })
        .unwrap_err()
        .to_string();
        assert!(error.contains(key));
        assert!(error.contains("LOCAL_INTERNAL_RPC_ENABLED=true"));
        assert!(!error.contains("secret-pem-body"));
    }
    for (env, local_enabled) in [
        (Environment::Local, true),
        (Environment::Develop, false),
        (Environment::Production, false),
    ] {
        assert!(
            should_serve_internal_rpc(env, local_enabled, |_| {
                panic!("credentials are loaded directly when enabled")
            })
            .unwrap()
        );
    }
}

#[test]
fn every_domain_error_maps_to_its_rpc_code() {
    for (error, expected) in [
        (CalendarMutationError::NotFound, ErrorCode::NotFound),
        (
            CalendarMutationError::OccurrenceNotFound,
            ErrorCode::OccurrenceNotFound,
        ),
        (CalendarMutationError::ReadOnly, ErrorCode::ReadOnly),
        (
            CalendarMutationError::NoWritableCalendar,
            ErrorCode::NoWritableCalendar,
        ),
        (CalendarMutationError::NotAttendee, ErrorCode::NotAttendee),
        (CalendarMutationError::NotOrganizer, ErrorCode::NotOrganizer),
        (
            CalendarMutationError::GuestsCannotInvite,
            ErrorCode::GuestsCannotInvite,
        ),
        (
            CalendarMutationError::GuestListHidden,
            ErrorCode::GuestListHidden,
        ),
        (
            CalendarMutationError::GuestsCannotModify,
            ErrorCode::GuestsCannotModify,
        ),
        (
            CalendarMutationError::AlreadyOnCalendar,
            ErrorCode::AlreadyOnCalendar,
        ),
        (
            CalendarMutationError::JoinRequestOpen,
            ErrorCode::JoinRequestOpen,
        ),
        (
            CalendarMutationError::CopyRefused("refused".into()),
            ErrorCode::CopyRefused,
        ),
        (CalendarMutationError::Snapshot, ErrorCode::Snapshot),
        (
            CalendarMutationError::InvalidInput("bad".into()),
            ErrorCode::InvalidInput,
        ),
        (
            CalendarMutationError::ReauthRequired("token".into()),
            ErrorCode::ReauthRequired,
        ),
        (
            CalendarMutationError::ProviderRejected("quota".into()),
            ErrorCode::ProviderRejected,
        ),
        (
            CalendarMutationError::Retryable("secret internal details".into()),
            ErrorCode::Retryable,
        ),
        (
            CalendarMutationError::PersistFailed("db secret details".into()),
            ErrorCode::PersistFailed,
        ),
    ] {
        let mapped = mutation_error(error);
        assert_eq!(mapped.code, expected);
        assert!(!mapped.message.contains("secret"));
    }

    assert_eq!(
        macro_call_error(MacroCallEventError::MeetingLink(
            MeetingLinkError::InvalidInput("bad".into())
        ))
        .code,
        ErrorCode::InvalidInput
    );
    let call_failed = macro_call_error(MacroCallEventError::MeetingLink(MeetingLinkError::Failed(
        "secret link error".into(),
    )));
    assert_eq!(call_failed.code, ErrorCode::MacroCallFailed);
    assert!(!call_failed.message.contains("secret"));

    for (error, expected) in [
        (
            DomainSchedulingError::Invalid("bad".into()),
            ErrorCode::InvalidInput,
        ),
        (DomainSchedulingError::NotFound, ErrorCode::NotFound),
        (DomainSchedulingError::Forbidden, ErrorCode::Forbidden),
        (DomainSchedulingError::Conflict, ErrorCode::Conflict),
        (
            DomainSchedulingError::CalendarUnavailable,
            ErrorCode::CalendarUnavailable,
        ),
        (
            DomainSchedulingError::CalendarRejected,
            ErrorCode::CalendarRejected,
        ),
        (DomainSchedulingError::RateLimited, ErrorCode::RateLimited),
        (DomainSchedulingError::Unavailable, ErrorCode::Unavailable),
    ] {
        assert_eq!(scheduling_error(error).code, expected);
    }
}

#[tokio::test]
async fn disabled_calendar_sync_refuses_every_rpc_with_failed_precondition() {
    let domain = Arc::new(FakeDomain::new());
    let (client, stop) = connect(
        Arc::clone(&domain),
        false,
        Some("spiffe://macro.com/prd/agent-harness-service"),
    )
    .await;
    let acting = user();

    let assert_disabled = |result: Result<(), calendar_service_rpc::CalendarRpcError>,
                           rpc: &str| {
        let err = result.expect_err(&format!("{rpc} should fail when sync disabled"));
        assert!(
            matches!(
                err,
                RpcError::Service {
                    code: ErrorCode::CalendarSyncDisabled,
                    ..
                }
            ),
            "{rpc} returned {err:?}"
        );
        assert_eq!(err.grpc_code(), tonic::Code::FailedPrecondition);
    };

    assert_disabled(
        client
            .create_event(acting.clone(), sample_create(false))
            .await
            .map(|_| ()),
        "CreateEvent",
    );
    assert_disabled(
        client
            .list_visible_calendars(acting.clone())
            .await
            .map(|_| ()),
        "ListVisibleCalendars",
    );
    assert_disabled(
        client
            .set_calendar_color(acting.clone(), Uuid::now_v7(), None)
            .await,
        "SetCalendarColor",
    );
    assert_disabled(
        client
            .update_event(
                acting.clone(),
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
    );
    assert_disabled(
        client
            .delete_event(
                acting.clone(),
                DeleteEventParams {
                    event_id: Uuid::now_v7(),
                    calendar_id: None,
                    scope: CalendarDeletionScope::All,
                },
            )
            .await,
        "DeleteEvent",
    );
    assert_disabled(
        client
            .respond_to_event(
                acting.clone(),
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
    );
    assert_disabled(
        client
            .invite_guests(
                acting.clone(),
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
    );
    assert_disabled(
        client
            .copy_shared_event(acting.clone(), Uuid::now_v7(), None)
            .await
            .map(|_| ()),
        "CopySharedEvent",
    );
    assert_disabled(
        client
            .respond_to_join_request(acting.clone(), Uuid::now_v7(), true)
            .await
            .map(|_| ()),
        "RespondToJoinRequest",
    );
    assert_disabled(
        client.get_settings(acting.clone(), None).await.map(|_| ()),
        "GetSettings",
    );
    assert_disabled(
        client
            .save_settings(
                acting.clone(),
                None,
                Profile {
                    id: Uuid::now_v7(),
                    name: "Host".to_owned(),
                    description: String::new(),
                    schedules: vec![],
                    default_schedule_id: None,
                    event_types: vec![],
                    revision: 1,
                },
            )
            .await
            .map(|_| ()),
        "SaveSettings",
    );
    assert_disabled(
        client
            .list_bookings_in_range(
                acting.clone(),
                None,
                Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2026, 6, 30, 0, 0, 0).unwrap(),
            )
            .await
            .map(|_| ()),
        "ListBookingsInRange",
    );
    assert_disabled(
        client
            .get_booking_insights(acting.clone(), None, sample_insight_query())
            .await
            .map(|_| ()),
        "GetBookingInsights",
    );
    assert_disabled(
        client
            .change_booking(acting.clone(), Uuid::now_v7(), BookingChange::Cancel)
            .await
            .map(|_| ()),
        "ChangeBooking",
    );
    assert_disabled(
        client
            .list_host_replacement_slots(
                acting,
                Uuid::now_v7(),
                NaiveDate::from_ymd_opt(2026, 6, 2).unwrap(),
            )
            .await
            .map(|_| ()),
        "ListHostReplacementSlots",
    );

    assert!(domain.calls().is_empty());
    stop.cancel();
}

#[tokio::test]
async fn enabled_server_routes_mutations_macro_calls_and_scheduling() {
    let domain = Arc::new(FakeDomain::new());
    let (client, stop) = connect(
        Arc::clone(&domain),
        true,
        Some("spiffe://macro.com/prd/document-storage-service"),
    )
    .await;
    let acting = user();

    let created = client
        .create_event(acting.clone(), sample_create(true))
        .await
        .unwrap();
    assert!(
        created
            .description
            .as_deref()
            .unwrap_or_default()
            .contains("https://macro.com/call/abc")
    );

    let updated = client
        .update_event(
            acting.clone(),
            UpdateEventParams {
                event_id: domain.event.id,
                calendar_id: None,
                patch: CalendarEventPatch::default(),
                scope: CalendarUpdateScope::All,
                macro_call: true,
            },
        )
        .await
        .unwrap();
    assert!(
        updated
            .description
            .as_deref()
            .unwrap_or_default()
            .contains("https://macro.com/call/abc")
    );

    client
        .set_calendar_color(
            acting.clone(),
            domain.calendar.id,
            Some(CalendarColor::parse("#123456").unwrap()),
        )
        .await
        .unwrap();

    let booking = client
        .change_booking(acting.clone(), domain.booking.id, BookingChange::Approve)
        .await
        .unwrap();
    assert_eq!(booking.id, domain.booking.id);

    let slots = client
        .list_host_replacement_slots(
            acting,
            domain.booking.id,
            NaiveDate::from_ymd_opt(2026, 6, 2).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(slots.len(), 1);

    assert!(domain.calls().contains(&"create_meeting_link"));
    assert!(domain.calls().contains(&"create_event"));
    assert!(domain.calls().contains(&"update_event"));
    assert!(domain.calls().contains(&"change_booking"));
    stop.cancel();
}

#[test]
fn invalid_input_errors_omit_emails_and_untrusted_values() {
    let attendee_err = mutation_error(CalendarMutationError::InvalidInput(
        r#"invalid attendee email: "private meeting note""#.into(),
    ));
    assert_eq!(attendee_err.code, ErrorCode::InvalidInput);
    assert_eq!(attendee_err.message, "invalid attendee email");
    assert!(!attendee_err.message.contains("private meeting note"));

    let reminder_err = mutation_error(CalendarMutationError::InvalidInput(
        r#"unsupported reminder method: "secret-channel""#.into(),
    ));
    assert_eq!(reminder_err.code, ErrorCode::InvalidInput);
    assert_eq!(reminder_err.message, "unsupported reminder method");
    assert!(!reminder_err.message.contains("secret-channel"));

    let video_err = scheduling_error(DomainSchedulingError::Invalid(
        "private-host@example.com can't add video meetings. Choose a Macro call or a custom location."
            .into(),
    ));
    assert_eq!(video_err.code, ErrorCode::InvalidInput);
    assert!(!video_err.message.contains("private-host@example.com"));
    assert!(video_err.message.contains("cannot add video meetings"));
}

#[tokio::test]
async fn detached_change_booking_task_is_tracked_for_shutdown_drain() {
    struct BlockingScheduling {
        started: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
        finished: Arc<std::sync::atomic::AtomicBool>,
        booking: DomainBooking,
    }

    impl DomainSchedulingAdministration for BlockingScheduling {
        async fn settings(
            &self,
            _user: &str,
            _team: Option<Uuid>,
        ) -> Result<DomainProfile, DomainSchedulingError> {
            unreachable!()
        }
        async fn save(
            &self,
            _user: &str,
            _team: Option<Uuid>,
            _profile: DomainProfile,
        ) -> Result<DomainProfile, DomainSchedulingError> {
            unreachable!()
        }
        async fn bookings_in_range(
            &self,
            _user: &str,
            _team: Option<Uuid>,
            _from: DateTime<Utc>,
            _to: DateTime<Utc>,
        ) -> Result<Vec<DomainBooking>, DomainSchedulingError> {
            unreachable!()
        }
        async fn booking_insights(
            &self,
            _user: &str,
            _team: Option<Uuid>,
            _query: DomainInsightQuery,
        ) -> Result<DomainInsights, DomainSchedulingError> {
            unreachable!()
        }
        async fn change_booking(
            &self,
            _user: &str,
            _booking_id: Uuid,
            _change: DomainBookingChange,
        ) -> Result<DomainBooking, DomainSchedulingError> {
            self.started.notify_one();
            self.release.notified().await;
            self.finished
                .store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(self.booking.clone())
        }
        async fn host_replacement_slots(
            &self,
            _user: &str,
            _booking_id: Uuid,
            _date: NaiveDate,
        ) -> Result<Vec<DomainSlot>, DomainSchedulingError> {
            unreachable!()
        }
    }

    let started = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let domain = FakeDomain::new();
    let booking_id = domain.booking.id;
    let blocking = Arc::new(BlockingScheduling {
        started: Arc::clone(&started),
        release: Arc::clone(&release),
        finished: Arc::clone(&finished),
        booking: domain.booking,
    });
    let detached_tasks = TaskTracker::new();
    let rpc = SchedulingAdministrationRpc::new(true, blocking, detached_tasks.clone());

    // Simulate a caller deadline dropping the RPC handler future mid-flight.
    let call = tokio::spawn(async move {
        let _ = rpc
            .change_booking(user(), booking_id, BookingChange::Approve)
            .await;
    });
    started.notified().await;
    call.abort();
    let _ = call.await;

    // Even after the caller future is dropped, the detached booking task is
    // still tracked so shutdown waits until it completes.
    detached_tasks.close();
    assert!(!detached_tasks.is_empty());
    let drain = tokio::spawn({
        let detached_tasks = detached_tasks.clone();
        async move {
            detached_tasks.wait().await;
        }
    });
    tokio::task::yield_now().await;
    assert!(!drain.is_finished());
    assert!(!finished.load(std::sync::atomic::Ordering::SeqCst));

    release.notify_one();
    drain.await.unwrap();
    assert!(finished.load(std::sync::atomic::Ordering::SeqCst));
}
