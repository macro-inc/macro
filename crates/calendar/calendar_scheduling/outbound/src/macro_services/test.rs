use super::*;
use calendar_events_core::labels::EventLabels;
use calendar_events_core::models::EventDetails;
use calendar_events_core::models::OwnOrganizers;
use calendar_scheduling_core::ports::AttachmentReadiness;
use chrono::NaiveDate;
use chrono::TimeZone;
use chrono_tz::Tz;
use rootcause::Report;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use {
    calendar_events_core::ics::CalendarEventIcs,
    calendar_events_core::join_requests::CalendarJoinRequest,
    calendar_events_core::models::AttendeeResponseStatus,
    calendar_events_core::models::CalendarAttendee,
    calendar_events_core::models::CalendarCapabilities,
    calendar_events_core::models::CalendarEventPatch,
    calendar_events_core::models::CalendarEventSourceContent,
    calendar_events_core::models::CalendarFreshness,
    calendar_events_core::models::CalendarMentionPreview,
    calendar_events_core::models::CalendarMentionRequestItem,
    calendar_events_core::models::CalendarOccurrence,
    calendar_events_core::models::CalendarOccurrenceCursor,
    calendar_events_core::models::CalendarProvider,
    calendar_events_core::models::CalendarSyncFailure,
    calendar_events_core::models::CalendarSyncHealth,
    calendar_events_core::models::CalendarSyncStatus, calendar_events_core::models::EventReminders,
    calendar_events_core::models::EventStatus, calendar_events_core::models::EventType,
    calendar_events_core::models::EventVisibility, calendar_events_core::models::GuestPolicy,
    calendar_events_core::models::MeetingCopy, calendar_events_core::models::OccurrenceException,
    calendar_events_core::models::OccurrenceListing, calendar_events_core::models::TeamOutOfOffice,
    calendar_events_core::models::ViewerCapabilities,
    calendar_events_core::models::VisibleCalendar,
    calendar_events_core::ports::CalendarMutationError,
    calendar_events_core::ports::CalendarRsvpScope,
    calendar_events_core::ports::CalendarUpdateScope,
};

const URL: &str = "https://macro.com/app/meet/join/0123456789abcdef0123456789abcdef";
const HOST: &str = "macro|host@example.com";
const HOST_EMAIL: &str = "host@example.com";
const PRIMARY: Uuid = Uuid::from_u128(0x1);
const COWORKER: Uuid = Uuid::from_u128(0x2);
const LINK: Uuid = Uuid::from_u128(0x3);

#[test]
fn a_calendar_refusal_ends_recovery_and_an_outage_does_not() {
    for refusal in [
        CalendarMutationError::NoWritableCalendar,
        CalendarMutationError::ReadOnly,
        CalendarMutationError::NotFound,
    ] {
        assert!(
            matches!(calendar_failure(&refusal), Error::CalendarRejected),
            "{refusal:?}"
        );
    }
    for outage in [
        CalendarMutationError::Retryable("timeout".into()),
        CalendarMutationError::PersistFailed("pool".into()),
        CalendarMutationError::ReauthRequired("token".into()),
        // Also reported when the write landed and only its read-back failed.
        CalendarMutationError::ProviderRejected("readback".into()),
    ] {
        assert!(
            matches!(calendar_failure(&outage), Error::CalendarUnavailable),
            "{outage:?}"
        );
    }
}

#[test]
fn an_idempotent_replay_keeps_the_link_already_on_the_event() {
    let description = format!(r#"<p>Join Macro call: <a href="{URL}">{URL}</a></p>"#);
    assert!(carries_url(None, Some(&description), URL));
    assert_eq!(
        first_macro_call_url(Some("Office"), Some(&description)).as_deref(),
        Some(URL)
    );
    assert!(!carries_url(Some("Office"), Some("notes"), URL));
}

fn calendar(id: Uuid, name: &str, is_primary: bool, counts: bool) -> VisibleCalendar {
    VisibleCalendar {
        id,
        email_link_id: LINK,
        email_address: HOST_EMAIL.to_owned(),
        name: name.to_owned(),
        color: None,
        custom_color: None,
        is_primary,
        is_writable: is_primary,
        is_subscription: false,
        contributes_to_availability: counts,
        sync_error: None,
        provider: CalendarProvider::Google,
        capabilities: CalendarCapabilities::google(),
        default_reminders: Vec::new(),
    }
}

fn starts_at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 16, 15, 0, 0).unwrap()
}

fn host_row(status: AttendeeResponseStatus, is_organizer: bool) -> CalendarAttendee {
    CalendarAttendee {
        email: HOST_EMAIL.to_owned(),
        display_name: None,
        response_status: status,
        is_organizer,
        is_optional: false,
        is_self: true,
        comment: None,
    }
}

fn guest_row(email: &str) -> CalendarAttendee {
    CalendarAttendee {
        email: email.to_owned(),
        is_self: false,
        ..host_row(AttendeeResponseStatus::Accepted, false)
    }
}

fn copy_on(calendar_id: Uuid) -> CalendarEventSourceContent {
    CalendarEventSourceContent {
        calendar_id,
        title: "Planning".to_owned(),
        description: None,
        location: None,
        event_type: EventType::Default,
        visibility: EventVisibility::Default,
        transparency: EventTransparency::Opaque,
        is_read_only: false,
        reminders: EventReminders::default(),
        creator_email: None,
        creator_name: None,
        color_id: None,
    }
}

/// A coworker's meeting on `calendar_id` that the host is not invited to.
fn listing(calendar_id: Uuid) -> OccurrenceListing {
    let time = EventTime::Timed {
        starts_at: starts_at(),
        ends_at: starts_at() + Duration::minutes(30),
        time_zone: None,
    };
    let id = Uuid::from_u128(0x10);
    OccurrenceListing {
        event: CalendarEvent {
            id,
            owner_id: HOST.to_owned(),
            ical_uid: "planning@example.com".to_owned(),
            calendar_id: Some(calendar_id),
            sources: vec![copy_on(calendar_id)],
            title: "Planning".to_owned(),
            description: None,
            location: None,
            status: EventStatus::Confirmed,
            visibility: EventVisibility::Default,
            transparency: EventTransparency::Opaque,
            event_type: EventType::Default,
            time: time.clone(),
            recurrence_lines: Vec::new(),
            organizer_email: Some("coworker@example.com".to_owned()),
            organizer_name: None,
            creator_email: None,
            creator_name: None,
            color_id: None,
            conference_url: None,
            conference_provider: None,
            sequence: 0,
            is_read_only: true,
            attendees: Vec::new(),
            reminders: EventReminders::default(),
            guest_policy: GuestPolicy::default(),
            is_snapshot: false,
            viewer_can: ViewerCapabilities::NONE,
            created_at: starts_at(),
            updated_at: starts_at(),
        },
        occurrence: CalendarOccurrence {
            event_id: id,
            occurrence_key: time.occurrence_key(),
            recurrence_id: None,
            time,
            is_cancelled: false,
        },
        link_id: LINK,
        exception: OccurrenceException::default(),
    }
}

struct FakeOccurrences {
    calendars: Vec<VisibleCalendar>,
    own_addresses: Vec<String>,
    listings: Vec<OccurrenceListing>,
    status: CalendarSyncStatus,
    health: CalendarSyncHealth,
    zone_of: fn(&str) -> Result<Option<Tz>, ()>,
    zone_reads: AtomicUsize,
}

impl CalendarSyncHealthReader for FakeOccurrences {
    async fn calendar_sync_health(
        &self,
        _requester_id: &str,
    ) -> Result<CalendarSyncHealth, Report> {
        Ok(self.health.clone())
    }
}

impl CalendarOccurrenceService for FakeOccurrences {
    async fn list_occurrences(
        &self,
        _requester_id: &str,
        range: OccurrenceRange,
        _cursor: Option<CalendarOccurrenceCursor>,
        _limit: u16,
    ) -> Result<Vec<OccurrenceListing>, Report> {
        // All-day rows are listed by their dates, as the calendar service lists them.
        Ok(self
            .listings
            .iter()
            .filter(|listing| match listing.occurrence.time {
                EventTime::AllDay {
                    start_date,
                    end_date,
                } => start_date < range.end_date && end_date > range.start_date,
                EventTime::Timed { .. } => true,
            })
            .cloned()
            .collect())
    }

    async fn sync_status(&self, _requester_id: &str) -> Result<CalendarSyncStatus, Report> {
        Ok(self.status)
    }

    async fn list_visible_calendars(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<VisibleCalendar>, Report> {
        Ok(self.calendars.clone())
    }

    async fn mention_previews(
        &self,
        _requester_id: &str,
        _items: Vec<CalendarMentionRequestItem>,
    ) -> Result<Vec<CalendarMentionPreview>, Report> {
        unreachable!("busy time resolves no mentions")
    }

    async fn list_team_out_of_office(
        &self,
        _requester_id: &str,
        _range: OccurrenceRange,
        _limit: u16,
    ) -> Result<Vec<TeamOutOfOffice>, Report> {
        unreachable!("busy time reads no teammate")
    }

    async fn time_zone(
        &self,
        requester_id: &str,
    ) -> Result<Option<calendar_events_core::time_zone::ResolvedTimeZone>, Report> {
        self.zone_reads.fetch_add(1, Ordering::SeqCst);
        let zone = (self.zone_of)(requester_id)
            .map_err(|()| rootcause::report!("time zone unavailable"))?;
        Ok(zone.map(
            |time_zone| calendar_events_core::time_zone::ResolvedTimeZone {
                time_zone,
                source: calendar_events_core::time_zone::TimeZoneSource::Setting,
            },
        ))
    }

    async fn meeting_copies(
        &self,
        _requester_id: &str,
        _event_id: calendar_event_id::CalendarEventId,
    ) -> Result<Vec<MeetingCopy>, Report> {
        unreachable!("busy time lists no copies")
    }

    async fn event_ics(
        &self,
        _requester_id: &str,
        _event_id: calendar_event_id::CalendarEventId,
    ) -> Result<Option<CalendarEventIcs>, Report> {
        unreachable!("busy time exports nothing")
    }
}

impl CalendarEventLabelReader for FakeOccurrences {
    fn event_labels<'a>(
        &'a self,
        _requester_id: &'a str,
        _event_ids: &'a [Uuid],
    ) -> Pin<Box<dyn Future<Output = Result<HashMap<Uuid, EventLabels>, Report>> + Send + 'a>> {
        unreachable!("busy time labels no event")
    }

    fn own_organizers<'a>(
        &'a self,
        _requester_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<OwnOrganizers, Report>> + Send + 'a>> {
        Box::pin(async move {
            Ok(OwnOrganizers {
                addresses: self.own_addresses.clone(),
                group_calendars: Vec::new(),
            })
        })
    }
}

/// The calendar service's listing, which only booking creation and form
/// attachment read: busy time must never read it (see `busy`), so `None`
/// fails a test that does. The events a booking creates and the changes it
/// writes to them are kept in `created` and `updated`; `stored` is the
/// description a read of the booking's event finds, `None` for an event the
/// host's calendar no longer has, and `reads` counts those reads.
#[derive(Default)]
struct FakeMutations {
    calendars: Option<Vec<VisibleCalendar>>,
    created: Mutex<Vec<CalendarEventDraft>>,
    updated: Mutex<Vec<CalendarEventPatch>>,
    stored: Option<String>,
    reads: AtomicUsize,
}

impl calendar_events_core::ports::CalendarMutationService for FakeMutations {
    async fn create_event(
        &self,
        _requester_id: &str,
        _email_link_id: Option<Uuid>,
        _calendar_id: Option<Uuid>,
        draft: CalendarEventDraft,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.created.lock().unwrap().push(draft);
        Ok(listing(PRIMARY).event)
    }

    async fn list_visible_calendars(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<VisibleCalendar>, CalendarMutationError> {
        Ok(self
            .calendars
            .clone()
            .expect("busy time reads calendars in process"))
    }

    async fn set_calendar_color(
        &self,
        _requester_id: &str,
        _calendar_id: Uuid,
        _color: Option<calendar_events_core::calendar_color::CalendarColor>,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("calendar colors are not exercised here")
    }

    async fn update_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        patch: CalendarEventPatch,
        _scope: CalendarUpdateScope,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        self.updated.lock().unwrap().push(patch);
        Ok(listing(PRIMARY).event)
    }

    async fn delete_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _scope: CalendarDeletionScope,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }

    async fn respond_to_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _response: AttendeeResponseStatus,
        _scope: CalendarRsvpScope,
        _responding_email: Option<String>,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }

    async fn invite_guests(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _guests: Vec<CalendarAttendeeInput>,
        _scope: CalendarUpdateScope,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }

    async fn copy_shared_event(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }

    async fn respond_to_join_request(
        &self,
        _requester_id: &str,
        _request_id: Uuid,
        _accept: bool,
    ) -> Result<CalendarJoinRequest, CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }

    async fn disconnect_calendar(
        &self,
        _requester_id: &str,
        _email_link_id: Uuid,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }
}

impl CalendarEventDetailsReader for FakeMutations {
    async fn details_for_update(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        _calendar_id: Option<Uuid>,
        _scope: &CalendarUpdateScope,
    ) -> Result<EventDetails, CalendarMutationError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let description = self.stored.clone().ok_or(CalendarMutationError::NotFound)?;
        Ok(EventDetails {
            title: "Intro — Guest".to_owned(),
            description: Some(description),
            location: None,
            visibility: EventVisibility::Default,
            time: None,
            recurrence_lines: Vec::new(),
            has_conference: false,
        })
    }
}

impl CalendarCreationRecoveryService for FakeMutations {
    async fn delete_created_event(
        &self,
        _requester_id: &str,
        _calendar_id: Uuid,
        _creation_key: Uuid,
    ) -> Result<(), CalendarMutationError> {
        unreachable!("busy time writes nothing")
    }
}

/// The host's busy ranges with their primary calendar and a coworker's
/// calendar they follow, which counts toward availability as `coworker_counts`.
async fn busy_with(coworker_counts: bool, listing: OccurrenceListing) -> Vec<BusyRange> {
    let calendars = MacroCalendars::new(
        Arc::new(FakeOccurrences {
            calendars: vec![
                calendar(PRIMARY, "Host", true, true),
                calendar(COWORKER, "Coworker", false, coworker_counts),
            ],
            own_addresses: vec![HOST_EMAIL.to_owned()],
            listings: vec![listing],
            status: CalendarSyncStatus::Ready,
            health: CalendarSyncHealth {
                calendars: vec![synced(PRIMARY, None), synced(COWORKER, None)],
                unlisted_inboxes: Vec::new(),
            },
            zone_of: |_| Ok(None),
            zone_reads: AtomicUsize::new(0),
        }),
        Arc::new(FakeMutations::default()),
        None,
    );
    calendars
        .busy(
            &[HOST.to_owned()],
            starts_at() - Duration::hours(1),
            starts_at() + Duration::hours(2),
            None,
            None,
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn a_calendar_turned_off_for_availability_frees_its_events() {
    assert!(busy_with(false, listing(COWORKER)).await.is_empty());
}

#[tokio::test]
async fn a_calendar_left_counting_blocks_its_events() {
    let busy = busy_with(true, listing(COWORKER)).await;
    assert_eq!(busy.len(), 1);
    assert_eq!(busy[0].host, HOST);
    assert_eq!(busy[0].start, starts_at());
}

#[tokio::test]
async fn a_copy_on_a_counted_calendar_blocks_the_event() {
    let mut meeting = listing(COWORKER);
    meeting.event.sources.push(copy_on(PRIMARY));
    assert_eq!(busy_with(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_meeting_the_host_attends_blocks_time_on_any_calendar() {
    let mut meeting = listing(COWORKER);
    meeting.event.attendees = vec![host_row(AttendeeResponseStatus::Accepted, false)];
    assert_eq!(busy_with(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_read_only_calendar_naming_the_host_organizer_is_no_attendance() {
    let mut meeting = listing(COWORKER);
    meeting.event.attendees = vec![
        host_row(AttendeeResponseStatus::Accepted, true),
        guest_row("guest@example.com"),
    ];
    assert!(busy_with(false, meeting).await.is_empty());
}

#[tokio::test]
async fn a_solo_event_listing_the_host_as_organizer_frees_with_its_calendar() {
    let mut entry = listing(COWORKER);
    entry.event.is_read_only = false;
    entry.event.attendees = vec![host_row(AttendeeResponseStatus::Accepted, true)];
    assert!(busy_with(false, entry).await.is_empty());
}

#[tokio::test]
async fn a_meeting_the_host_organizes_with_guests_blocks_time_on_any_calendar() {
    let mut meeting = listing(COWORKER);
    meeting.event.is_read_only = false;
    meeting.event.attendees = vec![
        host_row(AttendeeResponseStatus::Accepted, true),
        guest_row("guest@example.com"),
    ];
    assert_eq!(busy_with(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_declined_meeting_never_blocks_time() {
    let mut meeting = listing(PRIMARY);
    meeting.event.attendees = vec![host_row(AttendeeResponseStatus::Declined, false)];
    assert!(busy_with(true, meeting).await.is_empty());
}

#[tokio::test]
async fn an_event_on_a_calendar_the_listing_does_not_know_still_blocks_time() {
    assert_eq!(
        busy_with(false, listing(Uuid::from_u128(0x99))).await.len(),
        1
    );
}

#[tokio::test]
async fn a_copy_on_an_unknown_calendar_blocks_time_beside_a_turned_off_one() {
    let mut meeting = listing(COWORKER);
    meeting.event.sources.push(copy_on(Uuid::from_u128(0x99)));
    assert_eq!(busy_with(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_snapshot_on_a_turned_off_calendar_frees_the_host() {
    let mut snapshot = listing(COWORKER);
    snapshot.event.is_snapshot = true;
    snapshot.event.attendees = vec![host_row(AttendeeResponseStatus::Accepted, false)];
    assert!(busy_with(false, snapshot).await.is_empty());
}

const TEAMMATE_EMAIL: &str = "teammate@example.com";
const DELEGATED: Uuid = Uuid::from_u128(0x4);
const DELEGATED_LINK: Uuid = Uuid::from_u128(0x5);

/// The teammate who owns the calendar a copy is on, accepted and marked
/// `is_self`: Google marks the owner of the calendar a copy came from, and
/// the listing marks the delegated inbox a copy synced through.
fn teammate_self_row(status: AttendeeResponseStatus) -> CalendarAttendee {
    CalendarAttendee {
        email: TEAMMATE_EMAIL.to_owned(),
        is_self: true,
        ..host_row(status, false)
    }
}

/// The host invited to a copy that came from someone else's calendar, where
/// nothing marks their row `is_self`.
fn host_guest_row() -> CalendarAttendee {
    CalendarAttendee {
        is_self: false,
        ..host_row(AttendeeResponseStatus::Accepted, false)
    }
}

/// A meeting someone else organizes on the teammate's calendar.
fn teammate_meeting(calendar_id: Uuid) -> OccurrenceListing {
    let mut meeting = listing(calendar_id);
    meeting.event.attendees = vec![
        CalendarAttendee {
            is_organizer: true,
            ..guest_row("organizer@example.com")
        },
        teammate_self_row(AttendeeResponseStatus::Accepted),
    ];
    meeting
}

/// The host's busy ranges with their primary calendar and the primary
/// calendar of an inbox the teammate delegated to them, which counts toward
/// availability as `delegated_counts`; `meeting` syncs through that inbox.
async fn busy_delegated(delegated_counts: bool, mut meeting: OccurrenceListing) -> Vec<BusyRange> {
    meeting.link_id = DELEGATED_LINK;
    let calendars = MacroCalendars::new(
        Arc::new(FakeOccurrences {
            calendars: vec![
                calendar(PRIMARY, "Host", true, true),
                VisibleCalendar {
                    email_link_id: DELEGATED_LINK,
                    email_address: TEAMMATE_EMAIL.to_owned(),
                    ..calendar(DELEGATED, "Teammate", true, delegated_counts)
                },
            ],
            own_addresses: vec![HOST_EMAIL.to_owned()],
            listings: vec![meeting],
            status: CalendarSyncStatus::Ready,
            health: CalendarSyncHealth {
                calendars: vec![synced(PRIMARY, None), synced(DELEGATED, None)],
                unlisted_inboxes: Vec::new(),
            },
            zone_of: |_| Ok(None),
            zone_reads: AtomicUsize::new(0),
        }),
        Arc::new(FakeMutations::default()),
        None,
    );
    calendars
        .busy(
            &[HOST.to_owned()],
            starts_at() - Duration::hours(1),
            starts_at() + Duration::hours(2),
            None,
            None,
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn a_teammates_meeting_on_a_turned_off_shared_calendar_frees_the_host() {
    assert!(
        busy_with(false, teammate_meeting(COWORKER))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_teammates_meeting_the_host_is_also_invited_to_blocks_time() {
    let mut meeting = teammate_meeting(COWORKER);
    meeting.event.attendees.push(host_guest_row());
    assert_eq!(busy_with(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_delegators_meeting_on_a_turned_off_delegated_calendar_frees_the_host() {
    let mut meeting = teammate_meeting(DELEGATED);
    meeting.event.is_read_only = false;
    assert!(busy_delegated(false, meeting).await.is_empty());
}

#[tokio::test]
async fn a_delegators_meeting_the_host_is_also_invited_to_blocks_time() {
    let mut meeting = teammate_meeting(DELEGATED);
    meeting.event.is_read_only = false;
    meeting.event.attendees.push(host_guest_row());
    assert_eq!(busy_delegated(false, meeting).await.len(), 1);
}

#[tokio::test]
async fn a_delegators_decline_leaves_a_counted_calendar_busy() {
    let mut meeting = teammate_meeting(DELEGATED);
    meeting.event.is_read_only = false;
    meeting.event.attendees[1] = teammate_self_row(AttendeeResponseStatus::Declined);
    assert_eq!(busy_delegated(true, meeting).await.len(), 1);
}

#[tokio::test]
async fn the_hosts_decline_on_a_delegated_copy_frees_a_counted_calendar() {
    let mut meeting = teammate_meeting(DELEGATED);
    meeting.event.is_read_only = false;
    meeting.event.attendees.push(CalendarAttendee {
        response_status: AttendeeResponseStatus::Declined,
        ..host_guest_row()
    });
    assert!(busy_delegated(true, meeting).await.is_empty());
}

/// A meeting on a teammate's Outlook calendar as Microsoft Graph lists it:
/// Graph marks no row as the calendar's own, so `is_self` is only what the
/// listing marks, and on a read-only calendar it names the mailbox the copy
/// synced through as organizer.
fn outlook_teammate_meeting(calendar_id: Uuid, mailbox: &str) -> OccurrenceListing {
    let mut meeting = listing(calendar_id);
    meeting.event.attendees = vec![
        CalendarAttendee {
            email: mailbox.to_owned(),
            is_organizer: true,
            ..guest_row(mailbox)
        },
        guest_row(TEAMMATE_EMAIL),
    ];
    meeting
}

#[tokio::test]
async fn an_outlook_meeting_on_a_turned_off_shared_calendar_frees_the_host() {
    let mut meeting = outlook_teammate_meeting(COWORKER, HOST_EMAIL);
    meeting.event.attendees[0].is_self = true;
    assert!(busy_with(false, meeting).await.is_empty());
}

#[tokio::test]
async fn an_outlook_meeting_on_a_turned_off_delegated_calendar_frees_the_host() {
    let mut meeting = outlook_teammate_meeting(DELEGATED, "organizer@example.com");
    meeting.event.is_read_only = false;
    meeting.event.attendees[1].is_self = true;
    assert!(busy_delegated(false, meeting).await.is_empty());
}

#[tokio::test]
async fn an_outlook_meeting_the_host_is_invited_to_on_a_delegated_calendar_blocks_time() {
    let mut meeting = outlook_teammate_meeting(DELEGATED, "organizer@example.com");
    meeting.event.is_read_only = false;
    meeting.event.attendees[1].is_self = true;
    meeting.event.attendees.push(host_guest_row());
    assert_eq!(busy_delegated(false, meeting).await.len(), 1);
}

/// The host's all-day event on `date` alone, on their primary calendar.
fn all_day(date: NaiveDate) -> OccurrenceListing {
    let mut day = listing(PRIMARY);
    let time = EventTime::AllDay {
        start_date: date,
        end_date: date.succ_opt().unwrap(),
    };
    day.event.time = time.clone();
    day.occurrence.occurrence_key = time.occurrence_key();
    day.occurrence.time = time;
    day
}

const OTHER_HOST: &str = "macro|other@example.com";

/// Busy ranges of `hosts`, each listing `listings`, over `window`, with each
/// host's zone from `zone_of`, and how often busy time read a zone.
async fn busy_in(
    zone_of: fn(&str) -> Result<Option<Tz>, ()>,
    hosts: &[&str],
    window: (DateTime<Utc>, DateTime<Utc>),
    listings: Vec<OccurrenceListing>,
) -> (Vec<BusyRange>, usize) {
    let occurrences = Arc::new(FakeOccurrences {
        calendars: vec![calendar(PRIMARY, "Host", true, true)],
        own_addresses: vec![HOST_EMAIL.to_owned()],
        listings,
        status: CalendarSyncStatus::Ready,
        health: CalendarSyncHealth {
            calendars: vec![synced(PRIMARY, None)],
            unlisted_inboxes: Vec::new(),
        },
        zone_of,
        zone_reads: AtomicUsize::new(0),
    });
    let hosts: Vec<String> = hosts.iter().map(|host| (*host).to_owned()).collect();
    let busy = MacroCalendars::new(
        occurrences.clone(),
        Arc::new(FakeMutations::default()),
        None,
    )
    .busy(&hosts, window.0, window.1, None, None)
    .await
    .unwrap();
    (busy, occurrences.zone_reads.load(Ordering::SeqCst))
}

#[tokio::test]
async fn an_all_day_event_blocks_only_its_own_day_in_the_hosts_zone() {
    let (busy, _) = busy_in(
        |_| Ok(Some(chrono_tz::America::Los_Angeles)),
        &[HOST],
        (
            Utc.with_ymd_and_hms(2026, 12, 15, 8, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
        ),
        vec![all_day(NaiveDate::from_ymd_opt(2026, 12, 16).unwrap())],
    )
    .await;
    assert_eq!(busy.len(), 1);
    assert_eq!(
        (busy[0].start, busy[0].end),
        (
            Utc.with_ymd_and_hms(2026, 12, 16, 8, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
        )
    );
}

#[tokio::test]
async fn all_day_events_block_the_day_in_each_hosts_own_zone() {
    let (busy, _) = busy_in(
        |host| {
            Ok(Some(if host == HOST {
                chrono_tz::America::Los_Angeles
            } else {
                chrono_tz::Asia::Tokyo
            }))
        },
        &[HOST, OTHER_HOST],
        (
            Utc.with_ymd_and_hms(2026, 12, 15, 8, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
        ),
        vec![all_day(NaiveDate::from_ymd_opt(2026, 12, 16).unwrap())],
    )
    .await;
    let ranges: Vec<_> = busy
        .iter()
        .map(|range| (range.host.as_str(), range.start, range.end))
        .collect();
    assert_eq!(
        ranges,
        vec![
            (
                HOST,
                Utc.with_ymd_and_hms(2026, 12, 16, 8, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
            ),
            (
                OTHER_HOST,
                Utc.with_ymd_and_hms(2026, 12, 15, 15, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2026, 12, 16, 15, 0, 0).unwrap(),
            ),
        ]
    );
}

#[tokio::test]
async fn an_all_day_event_on_the_next_utc_date_blocks_a_host_ahead_of_utc() {
    // Tokyo's Dec 17 begins at 15:00 UTC on Dec 16, inside this window.
    let (busy, _) = busy_in(
        |_| Ok(Some(chrono_tz::Asia::Tokyo)),
        &[HOST],
        (
            Utc.with_ymd_and_hms(2026, 12, 15, 23, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 16, 23, 0, 0).unwrap(),
        ),
        vec![all_day(NaiveDate::from_ymd_opt(2026, 12, 17).unwrap())],
    )
    .await;
    assert_eq!(busy.len(), 1);
    assert_eq!(
        (busy[0].start, busy[0].end),
        (
            Utc.with_ymd_and_hms(2026, 12, 16, 15, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 17, 15, 0, 0).unwrap(),
        )
    );
}

#[tokio::test]
async fn an_all_day_event_covers_every_offset_when_the_hosts_zone_is_unknown_or_unreadable() {
    for zone_of in [(|_| Ok(None)) as fn(&str) -> Result<Option<Tz>, ()>, |_| {
        Err(())
    }] {
        let (busy, _) = busy_in(
            zone_of,
            &[HOST],
            (
                Utc.with_ymd_and_hms(2026, 12, 15, 8, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
            ),
            vec![all_day(NaiveDate::from_ymd_opt(2026, 12, 16).unwrap())],
        )
        .await;
        assert_eq!(busy.len(), 1);
        assert_eq!(
            (busy[0].start, busy[0].end),
            (
                Utc.with_ymd_and_hms(2026, 12, 15, 10, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2026, 12, 17, 12, 0, 0).unwrap(),
            )
        );
    }
}

#[tokio::test]
async fn an_all_day_event_starts_after_a_skipped_midnight() {
    // Clocks in Santiago jump from midnight to 1 AM on 2026-09-06.
    let (busy, _) = busy_in(
        |_| Ok(Some(chrono_tz::America::Santiago)),
        &[HOST],
        (
            Utc.with_ymd_and_hms(2026, 9, 5, 4, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 9, 7, 4, 0, 0).unwrap(),
        ),
        vec![all_day(NaiveDate::from_ymd_opt(2026, 9, 6).unwrap())],
    )
    .await;
    assert_eq!(busy.len(), 1);
    assert_eq!(
        (busy[0].start, busy[0].end),
        (
            Utc.with_ymd_and_hms(2026, 9, 6, 4, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 9, 7, 3, 0, 0).unwrap(),
        )
    );
}

#[tokio::test]
async fn an_all_day_event_starts_at_the_first_of_a_repeated_midnight() {
    // Clocks in Havana fell back from 1 AM to midnight on 2023-11-05.
    let (busy, _) = busy_in(
        |_| Ok(Some(chrono_tz::America::Havana)),
        &[HOST],
        (
            Utc.with_ymd_and_hms(2023, 11, 4, 4, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2023, 11, 6, 5, 0, 0).unwrap(),
        ),
        vec![all_day(NaiveDate::from_ymd_opt(2023, 11, 5).unwrap())],
    )
    .await;
    assert_eq!(busy.len(), 1);
    assert_eq!(
        (busy[0].start, busy[0].end),
        (
            Utc.with_ymd_and_hms(2023, 11, 5, 4, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2023, 11, 6, 5, 0, 0).unwrap(),
        )
    );
}

#[tokio::test]
async fn timed_and_free_all_day_events_never_read_the_hosts_zone() {
    let mut free_day = all_day(NaiveDate::from_ymd_opt(2026, 12, 16).unwrap());
    free_day.event.transparency = EventTransparency::Transparent;
    let (busy, zone_reads) = busy_in(
        |_| Ok(Some(chrono_tz::America::Los_Angeles)),
        &[HOST],
        (
            Utc.with_ymd_and_hms(2026, 11, 16, 8, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 17, 8, 0, 0).unwrap(),
        ),
        vec![listing(PRIMARY), free_day],
    )
    .await;
    assert_eq!(busy.len(), 1);
    assert_eq!(zone_reads, 0);
}

/// What a calendar that retries after a transient failure shows in Settings.
const RETRYING: &str = "Microsoft calendar synchronization will retry";

/// A calendar's sync state: its last successful sync `synced_minutes_ago`
/// (`None` before its first), with the latest attempt's `failure`.
fn freshness(
    calendar_id: Uuid,
    synced_minutes_ago: Option<i64>,
    failure: Option<CalendarSyncFailure>,
) -> CalendarFreshness {
    CalendarFreshness {
        calendar_id,
        refresh_due_at: synced_minutes_ago.map(|minutes| Utc::now() - Duration::minutes(minutes)),
        failure,
    }
}

/// A calendar whose last sync succeeded a minute ago, unless `failure` says
/// the attempt after it failed.
fn synced(calendar_id: Uuid, failure: Option<CalendarSyncFailure>) -> CalendarFreshness {
    freshness(calendar_id, Some(1), failure)
}

/// The coworker's calendar, counting toward availability as `counts`, with
/// the sync error its Settings row shows.
fn coworker(counts: bool, badge: Option<&str>) -> VisibleCalendar {
    VisibleCalendar {
        sync_error: badge.map(str::to_owned),
        ..calendar(COWORKER, "Coworker", false, counts)
    }
}

/// The host's calendars holding the coworker's meeting: what the in-process
/// reads return (`status` is the account-level sync status) and, as
/// `listing`, the calendar service's listing booking creation reads.
fn host(
    calendars: Vec<VisibleCalendar>,
    health: CalendarSyncHealth,
    status: CalendarSyncStatus,
) -> MacroCalendars<FakeOccurrences, FakeMutations> {
    MacroCalendars::new(
        Arc::new(FakeOccurrences {
            calendars: calendars.clone(),
            own_addresses: vec![HOST_EMAIL.to_owned()],
            listings: vec![listing(COWORKER)],
            status,
            health,
            zone_of: |_| Ok(None),
            zone_reads: AtomicUsize::new(0),
        }),
        Arc::new(FakeMutations {
            calendars: Some(calendars),
            ..Default::default()
        }),
        None,
    )
}

async fn busy_for(
    host: &MacroCalendars<FakeOccurrences, FakeMutations>,
) -> Result<Vec<BusyRange>, Error> {
    busy_on(host, None).await
}

/// Busy time for a link booking on `inbox`, or on the host's primary inbox.
async fn busy_on(
    host: &MacroCalendars<FakeOccurrences, FakeMutations>,
    inbox: Option<Uuid>,
) -> Result<Vec<BusyRange>, Error> {
    host.busy(
        &[HOST.to_owned()],
        starts_at() - Duration::hours(1),
        starts_at() + Duration::hours(2),
        None,
        inbox,
    )
    .await
}

/// Busy time beside the host's healthy primary calendar, with the coworker's
/// calendar in the sync state `coworker_sync`.
async fn busy_beside(
    coworker: VisibleCalendar,
    coworker_sync: CalendarFreshness,
    status: CalendarSyncStatus,
) -> Result<Vec<BusyRange>, Error> {
    busy_for(&host(
        vec![calendar(PRIMARY, "Host", true, true), coworker],
        CalendarSyncHealth {
            calendars: vec![synced(PRIMARY, None), coworker_sync],
            unlisted_inboxes: Vec::new(),
        },
        status,
    ))
    .await
}

#[tokio::test]
async fn a_failing_calendar_with_busy_off_never_blocks_booking() {
    // It last synced three days ago and then failed for good.
    let busy = busy_beside(
        coworker(false, Some("Not Found")),
        freshness(
            COWORKER,
            Some(3 * 24 * 60),
            Some(CalendarSyncFailure::Permanent),
        ),
        CalendarSyncStatus::Ready,
    )
    .await
    .unwrap();
    assert!(busy.is_empty());
}

#[tokio::test]
async fn a_counting_calendar_failing_briefly_offers_time_around_its_stored_events() {
    let busy = busy_beside(
        coworker(true, Some(RETRYING)),
        freshness(COWORKER, Some(5), Some(CalendarSyncFailure::Transient)),
        CalendarSyncStatus::Ready,
    )
    .await
    .unwrap();
    assert_eq!(busy.len(), 1);
    assert_eq!(busy[0].start, starts_at());
}

#[tokio::test]
async fn a_counting_calendar_failing_past_the_window_refuses() {
    let refused = busy_beside(
        coworker(true, Some(RETRYING)),
        freshness(COWORKER, Some(120), Some(CalendarSyncFailure::Transient)),
        CalendarSyncStatus::Ready,
    )
    .await;
    assert!(matches!(refused, Err(Error::CalendarUnavailable)));
}

#[tokio::test]
async fn a_counting_calendar_failing_for_good_refuses_at_once() {
    let refused = busy_beside(
        coworker(true, Some("Microsoft could not synchronize this calendar")),
        synced(COWORKER, Some(CalendarSyncFailure::Permanent)),
        CalendarSyncStatus::Ready,
    )
    .await;
    assert!(matches!(refused, Err(Error::CalendarUnavailable)));
}

#[tokio::test]
async fn a_counting_calendar_that_lost_its_grant_refuses_at_once() {
    let refused = busy_beside(
        coworker(true, Some("Reconnect Microsoft calendar")),
        synced(COWORKER, Some(CalendarSyncFailure::ReauthRequired)),
        CalendarSyncStatus::Ready,
    )
    .await;
    assert!(matches!(refused, Err(Error::CalendarUnavailable)));
}

#[tokio::test]
async fn an_account_catching_up_only_on_a_busy_off_calendar_still_offers_time() {
    // Outlook keeps an account syncing until each of its calendars has
    // synced once.
    let busy = busy_beside(
        coworker(false, None),
        freshness(COWORKER, None, Some(CalendarSyncFailure::Transient)),
        CalendarSyncStatus::Syncing,
    )
    .await
    .unwrap();
    assert!(busy.is_empty());
}

#[tokio::test]
async fn a_counting_calendar_on_its_first_sync_refuses() {
    let refused = busy_beside(
        coworker(true, None),
        freshness(COWORKER, None, Some(CalendarSyncFailure::Transient)),
        CalendarSyncStatus::Syncing,
    )
    .await;
    assert!(matches!(refused, Err(Error::CalendarUnavailable)));
}

#[tokio::test]
async fn an_inbox_whose_calendars_are_not_listed_yet_refuses() {
    let refused = busy_for(&host(
        vec![calendar(PRIMARY, "Host", true, true)],
        CalendarSyncHealth {
            calendars: vec![synced(PRIMARY, None)],
            unlisted_inboxes: vec![Uuid::from_u128(0x4)],
        },
        CalendarSyncStatus::Syncing,
    ))
    .await;
    assert!(matches!(refused, Err(Error::CalendarUnavailable)));
}

#[tokio::test]
async fn a_primary_calendar_failing_briefly_still_takes_the_booking() {
    let host = host(
        vec![VisibleCalendar {
            sync_error: Some(RETRYING.to_owned()),
            ..calendar(PRIMARY, "Host", true, true)
        }],
        CalendarSyncHealth {
            calendars: vec![freshness(
                PRIMARY,
                Some(5),
                Some(CalendarSyncFailure::Transient),
            )],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(busy_for(&host).await.is_ok());
    assert_eq!(host.creation_calendar(HOST, None).await.unwrap(), PRIMARY);
}

#[tokio::test]
async fn a_primary_calendar_that_lost_its_grant_takes_no_booking_even_with_busy_off() {
    let host = host(
        vec![
            VisibleCalendar {
                sync_error: Some("Reconnect Microsoft calendar".to_owned()),
                ..calendar(PRIMARY, "Host", true, false)
            },
            coworker(true, None),
        ],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, Some(CalendarSyncFailure::ReauthRequired)),
                synced(COWORKER, None),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(matches!(
        busy_for(&host).await,
        Err(Error::CalendarUnavailable)
    ));
    assert!(matches!(
        host.creation_calendar(HOST, None).await,
        Err(Error::CalendarUnavailable)
    ));
}

#[tokio::test]
async fn attaching_a_booking_link_follows_the_availability_rule() {
    let primary = || calendar(PRIMARY, "Host", true, true);
    let busy_off_failing = host(
        vec![primary(), coworker(false, Some("Not Found"))],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, None),
                synced(COWORKER, Some(CalendarSyncFailure::Permanent)),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(busy_off_failing.ready(HOST, None).await.is_ok());

    let counting_stale = host(
        vec![primary(), coworker(true, Some(RETRYING))],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, None),
                freshness(COWORKER, Some(120), Some(CalendarSyncFailure::Transient)),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(matches!(
        counting_stale.ready(HOST, None).await,
        Err(Error::CalendarUnavailable)
    ));
}

#[tokio::test]
async fn a_calendar_listed_after_the_calendar_listing_counts_until_it_syncs() {
    let unsynced = busy_for(&host(
        vec![calendar(PRIMARY, "Host", true, true)],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, None),
                freshness(COWORKER, None, Some(CalendarSyncFailure::Transient)),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Syncing,
    ))
    .await;
    assert!(matches!(unsynced, Err(Error::CalendarUnavailable)));

    let synced_since = busy_for(&host(
        vec![calendar(PRIMARY, "Host", true, true)],
        CalendarSyncHealth {
            calendars: vec![synced(PRIMARY, None), synced(COWORKER, None)],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    ))
    .await
    .unwrap();
    assert_eq!(synced_since.len(), 1, "its events still block their time");
}

const WORK_LINK: Uuid = Uuid::from_u128(0x5);
const WORK: Uuid = Uuid::from_u128(0x6);
const WORK_EMAIL: &str = "host@work.example";

/// The primary calendar of the host's second connected inbox, counting
/// toward availability as `counts`.
fn work_calendar(counts: bool) -> VisibleCalendar {
    VisibleCalendar {
        email_link_id: WORK_LINK,
        email_address: WORK_EMAIL.to_owned(),
        ..calendar(WORK, "Work", true, counts)
    }
}

#[tokio::test]
async fn a_link_on_a_second_inbox_books_on_that_inbox_primary_calendar() {
    let host = host(
        vec![
            calendar(PRIMARY, "Host", true, true),
            coworker(true, None),
            work_calendar(true),
        ],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, None),
                synced(COWORKER, None),
                synced(WORK, None),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert_eq!(
        host.creation_calendar(HOST, Some(WORK_LINK)).await.unwrap(),
        WORK
    );
    assert_eq!(host.creation_calendar(HOST, None).await.unwrap(), PRIMARY);
    assert!(busy_on(&host, Some(WORK_LINK)).await.is_ok());
    assert!(host.ready(HOST, Some(WORK_LINK)).await.is_ok());
    assert_eq!(
        host.booking_accounts(HOST).await.unwrap(),
        vec![
            BookingAccount {
                email_link_id: LINK,
                email_address: HOST_EMAIL.to_owned(),
                video_meetings: true,
            },
            BookingAccount {
                email_link_id: WORK_LINK,
                email_address: WORK_EMAIL.to_owned(),
                video_meetings: true,
            },
        ],
        "one account per inbox with a primary calendar the host can write"
    );
}

#[tokio::test]
async fn a_link_whose_inbox_lost_its_grant_offers_no_time_and_never_falls_back() {
    // With Busy off on the work calendar, only its booking check can refuse.
    let host = host(
        vec![calendar(PRIMARY, "Host", true, true), work_calendar(false)],
        CalendarSyncHealth {
            calendars: vec![
                synced(PRIMARY, None),
                synced(WORK, Some(CalendarSyncFailure::ReauthRequired)),
            ],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(matches!(
        busy_on(&host, Some(WORK_LINK)).await,
        Err(Error::CalendarUnavailable)
    ));
    assert!(matches!(
        host.creation_calendar(HOST, Some(WORK_LINK)).await,
        Err(Error::CalendarUnavailable)
    ));
    assert!(matches!(
        host.ready(HOST, Some(WORK_LINK)).await,
        Err(Error::CalendarUnavailable)
    ));
    assert!(
        busy_on(&host, None).await.is_ok(),
        "links on the primary inbox still offer time"
    );
}

#[tokio::test]
async fn a_link_whose_inbox_was_removed_offers_no_time() {
    let host = host(
        vec![calendar(PRIMARY, "Host", true, true)],
        CalendarSyncHealth {
            calendars: vec![synced(PRIMARY, None)],
            unlisted_inboxes: Vec::new(),
        },
        CalendarSyncStatus::Ready,
    );
    assert!(matches!(
        busy_on(&host, Some(WORK_LINK)).await,
        Err(Error::CalendarUnavailable)
    ));
    assert!(matches!(
        host.creation_calendar(HOST, Some(WORK_LINK)).await,
        Err(Error::CalendarUnavailable)
    ));
}

mod booking_event;
