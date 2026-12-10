use super::*;
use crate::models::{
    ActorInboxes, AppliedGoogleGrant, CalendarAttendee, CalendarAttendeeInput,
    CalendarBackfillJobKey, CalendarCreationTarget, CalendarEventOverride, CalendarEventSource,
    CalendarLinkTokenIdentity, CalendarOccurrenceCursor, CalendarProvider, CalendarSyncFailure,
    CalendarSyncStatus, CalendarWatchRelease, ConferenceChange, DisconnectedCalendar, EventDetails,
    EventStart, EventStatus, EventTransparency, EventType, EventVisibility,
    GoogleCalendarSyncSnapshot, GoogleWatchChannel, GuestPolicy, InboxOwnership,
    OutOfOfficeAutoDeclineMode, OutOfOfficeProperties, OwnedInbox, ProviderCalendar,
    ProviderCalendarTarget, ProviderEventSource, StoredGoogleCalendar, ViewerCapabilities,
    VisibleCalendar,
};
use crate::ports::RetiredCalendarEvent;
use chrono::{Duration, TimeZone};
use std::sync::{Arc, Mutex};

/// The inbox the fixture targets sync through: the link
/// [`ActorInboxes::sole`] gives its inbox.
const SELF_LINK: Uuid = Uuid::nil();

fn owned(link_id: Uuid, email: &str) -> OwnedInbox {
    OwnedInbox {
        link_id,
        email: email.to_string(),
        provider: super::super::models::CalendarProvider::Google,
        writable_calendar_ids: Vec::new(),
        ownership: InboxOwnership::Own,
    }
}

fn linked(link_id: Uuid, email: &str) -> OwnedInbox {
    OwnedInbox {
        ownership: InboxOwnership::Linked,
        ..owned(link_id, email)
    }
}

fn token_identity() -> CalendarLinkTokenIdentity {
    CalendarLinkTokenIdentity {
        binding: None,
        fusionauth_user_id: "fusion-user".to_string(),
        email_address: "self@example.com".to_string(),
        provider: super::super::models::CalendarProvider::Google,
    }
}

fn mutation_target(is_read_only: bool) -> CalendarEventMutationTarget {
    CalendarEventMutationTarget {
        observed_access_role: Some(if is_read_only { "reader" } else { "owner" }.to_owned()),
        event_id: Uuid::now_v7(),
        is_read_only,
        provider_event_id: "instance-id".to_string(),
        provider_recurring_event_id: Some("master-id".to_string()),
        owner_id: "macro|self@example.com".to_string(),
        email_link_id: SELF_LINK,
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        token_identity: token_identity(),
        actor: Some(ActorInboxes::sole("self@example.com")),
        organizer_email: Some("self@example.com".to_string()),
        guest_policy: GuestPolicy::default(),
        is_snapshot: false,
        organizer_copy_calendar_id: None,
    }
}

fn echo_attendee(email: &str, is_self: bool) -> CalendarAttendee {
    CalendarAttendee {
        email: email.to_string(),
        display_name: None,
        response_status: AttendeeResponseStatus::NeedsAction,
        is_organizer: false,
        is_optional: false,
        is_self,
        comment: None,
    }
}

fn creation_target(is_read_only: bool) -> CalendarCreationTarget {
    CalendarCreationTarget {
        observed_access_role: Some(if is_read_only { "reader" } else { "owner" }.to_owned()),
        owner_id: "macro|self@example.com".to_string(),
        email_link_id: SELF_LINK,
        account_id: Uuid::now_v7(),
        calendar_id: Uuid::now_v7(),
        provider_calendar_id: "primary".to_string(),
        is_read_only,
        is_primary: true,
        token_identity: token_identity(),
        actor: Some(ActorInboxes::sole("self@example.com")),
    }
}

fn timed_time() -> EventTime {
    let starts_at = Utc.with_ymd_and_hms(2026, 8, 6, 14, 0, 0).unwrap();
    EventTime::Timed {
        starts_at,
        ends_at: starts_at + Duration::hours(1),
        time_zone: Some("UTC".to_string()),
    }
}

fn echo_upsert(target_owner: &str) -> CalendarEventUpsert {
    let id = Uuid::now_v7();
    CalendarEventUpsert {
        event: CalendarEvent {
            id,
            owner_id: target_owner.to_string(),
            ical_uid: "echo@example.com".to_string(),
            calendar_id: Some(Uuid::now_v7()),
            sources: Vec::new(),
            title: "Echo".to_string(),
            description: None,
            location: None,
            status: EventStatus::Confirmed,
            visibility: EventVisibility::Default,
            transparency: EventTransparency::Opaque,
            event_type: EventType::Default,
            time: timed_time(),
            recurrence_lines: Vec::new(),
            organizer_email: None,
            organizer_name: None,
            creator_email: None,
            creator_name: None,
            color_id: None,
            conference_url: None,
            conference_provider: None,
            sequence: 0,
            is_read_only: false,
            attendees: Vec::new(),
            reminders: EventReminders::default(),
            guest_policy: GuestPolicy::default(),
            is_snapshot: false,
            viewer_can: ViewerCapabilities::NONE,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        },
        source: CalendarEventSource::Google(ProviderEventSource {
            automatic_decline: None,
            binding: None,
            observed_access_role: Some("owner".to_owned()),
            email_link_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            calendar_id: Uuid::now_v7(),
            provider_event_id: "echo-id".to_string(),
            provider_recurring_event_id: None,
            provider_etag: None,
            raw_payload: serde_json::json!({}),
        }),
        overrides: Vec::new(),
        occurrences: Vec::new(),
    }
}

fn draft() -> CalendarEventDraft {
    CalendarEventDraft {
        idempotency_key: None,
        title: "New event".to_string(),
        description: None,
        location: None,
        time: timed_time(),
        attendees: vec![CalendarAttendeeInput {
            email: "guest@example.com".to_string(),
            is_optional: false,
            response_status: None,
        }],
        recurrence_lines: Vec::new(),
        visibility: None,
        transparency: None,
        reminders: None,
        conference: None,
        out_of_office: None,
        guest_policy: None,
    }
}

#[derive(Clone)]
struct FakeRepo {
    replacements: Arc<Mutex<Vec<crate::replacement::CalendarReplacement>>>,
    mutation_target: Option<CalendarEventMutationTarget>,
    /// Series attendees a mutation carries forward RSVP/optional state from.
    stored_attendees: Vec<CalendarAttendee>,
    /// Occurrence override attendees; `None` means the occurrence inherits the
    /// series list.
    occurrence_override_attendees: Option<Vec<CalendarAttendee>>,
    creation_target: Option<CalendarCreationTarget>,
    persisted_event_id: Option<Uuid>,
    /// What the upsert reports doing to the row. `Created` by default, since
    /// most fixtures persist a fresh event.
    write_change: CalendarEventChange,
    upserts: Arc<Mutex<Vec<CalendarEventUpsert>>>,
    removed_sources: Arc<Mutex<Vec<(Uuid, Uuid, String)>>>,
    /// Per-event fates `remove_provider_source` reports back.
    retired_events: Vec<RetiredCalendarEvent>,
    disconnected: Option<DisconnectedCalendar>,
    disconnect_requests: Arc<Mutex<Vec<(String, Uuid)>>>,
    /// What storing a calendar color reports.
    calendar_color_write: crate::calendar_color::CalendarColorWrite,
    visible_calendars: Vec<VisibleCalendar>,
    fail_list_visible: bool,
    fail_owned_inboxes: bool,
    fail_remove_source: bool,
    /// Guest policies recorded after the provider refused an invite.
    recorded_guest_policies: Arc<Mutex<Vec<(Uuid, GuestPolicy)>>>,
    /// Stored details a guest's update is compared against.
    event_details: Option<EventDetails>,
    /// The occurrence key of every stored-details read.
    details_requests: Arc<Mutex<Vec<Option<String>>>>,
    /// What `event_export` resolves for the requester.
    export: Option<crate::ics::CalendarEventExport>,
    /// Inboxes a sync was scheduled for.
    scheduled_syncs: Arc<Mutex<Vec<Uuid>>>,
    /// Join requests, keyed by event and requester like the table.
    join_requests: Arc<Mutex<Vec<crate::join_requests::CalendarJoinRequest>>>,
    /// The requester's copies of the addressed meeting.
    meeting_copies: Vec<crate::models::MeetingCopy>,
    /// Guest copies a write reports aligning with its organizer's policy.
    aligned_copies: Vec<crate::models::AlignedGuestCopy>,
    /// Copies on other calendars, addressed by their calendar id.
    copy_targets: Vec<CalendarEventMutationTarget>,
}

impl Default for FakeRepo {
    fn default() -> Self {
        Self {
            replacements: Default::default(),
            mutation_target: None,
            stored_attendees: Vec::new(),
            occurrence_override_attendees: None,
            creation_target: None,
            persisted_event_id: None,
            write_change: CalendarEventChange::Created,
            upserts: Default::default(),
            removed_sources: Default::default(),
            retired_events: Vec::new(),
            disconnected: None,
            disconnect_requests: Default::default(),
            visible_calendars: Vec::new(),
            fail_list_visible: false,
            fail_owned_inboxes: false,
            fail_remove_source: false,
            calendar_color_write: crate::calendar_color::CalendarColorWrite::NotVisible,
            recorded_guest_policies: Default::default(),
            event_details: None,
            details_requests: Default::default(),
            export: None,
            scheduled_syncs: Default::default(),
            join_requests: Default::default(),
            meeting_copies: Vec::new(),
            aligned_copies: Vec::new(),
            copy_targets: Vec::new(),
        }
    }
}

impl CalendarRepository for FakeRepo {
    async fn apply_google_grant(
        &self,
        _email_link_id: Uuid,
        _scopes: crate::models::GoogleScopeSet,
        _intent: crate::models::CalendarGrantIntent,
    ) -> Result<AppliedGoogleGrant, rootcause::Report> {
        unreachable!()
    }

    async fn disconnect_provider_calendar(
        &self,
        requester_id: &str,
        email_link_id: Uuid,
    ) -> Result<Option<DisconnectedCalendar>, rootcause::Report> {
        self.disconnect_requests
            .lock()
            .unwrap()
            .push((requester_id.to_string(), email_link_id));
        Ok(self.disconnected.clone())
    }

    async fn upsert_event(
        &self,
        write: CalendarEventWrite,
    ) -> Result<CalendarEventWriteOutcome, rootcause::Report> {
        let CalendarEventWrite::UserMutation(upsert) = write else {
            panic!("mutations must persist through the UserMutation authority");
        };
        let owner_id = upsert.event.owner_id.clone();
        let team_ooo_changed = upsert.event.event_type == EventType::OutOfOffice;
        self.upserts.lock().unwrap().push(upsert);
        Ok(CalendarEventWriteOutcome {
            event_id: self.persisted_event_id.unwrap_or_else(Uuid::now_v7),
            owner_id,
            change: self.write_change,
            team_ooo_changed,
            aligned_copies: self.aligned_copies.clone(),
        })
    }

    async fn list_occurrences(
        &self,
        _requester_id: &str,
        _range: OccurrenceRange,
        _cursor: Option<CalendarOccurrenceCursor>,
        _limit: u16,
    ) -> Result<Vec<crate::models::OccurrenceListing>, rootcause::Report> {
        unreachable!()
    }

    async fn sync_status(
        &self,
        _requester_id: &str,
    ) -> Result<CalendarSyncStatus, rootcause::Report> {
        unreachable!()
    }

    async fn mention_previews(
        &self,
        _requester_id: &str,
        _items: Vec<crate::models::CalendarMentionRequestItem>,
        _now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Vec<crate::models::CalendarMentionPreview>, rootcause::Report> {
        unreachable!()
    }

    async fn meeting_copies(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
    ) -> Result<Vec<crate::models::MeetingCopy>, rootcause::Report> {
        Ok(self.meeting_copies.clone())
    }

    async fn event_export(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
    ) -> Result<Option<crate::ics::CalendarEventExport>, rootcause::Report> {
        Ok(self.export.clone())
    }

    async fn forwarded_copy(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
    ) -> Result<Option<crate::ics::ForwardedCopy>, rootcause::Report> {
        Ok(None)
    }

    async fn open_join_request(
        &self,
        event_id: Uuid,
        requester_id: &str,
        requester_email: &str,
    ) -> Result<(crate::join_requests::CalendarJoinRequest, bool), rootcause::Report> {
        use crate::join_requests::{CalendarJoinRequest, CalendarJoinRequestStatus};
        let mut requests = self.join_requests.lock().unwrap();
        if let Some(existing) = requests
            .iter()
            .find(|request| request.event_id == event_id && request.requester_id == requester_id)
        {
            return Ok((existing.clone(), false));
        }
        let request = CalendarJoinRequest {
            id: Uuid::now_v7(),
            event_id,
            requester_id: requester_id.to_string(),
            requester_email: requester_email.to_string(),
            status: CalendarJoinRequestStatus::Pending,
            created_at: Utc::now(),
        };
        requests.push(request.clone());
        Ok((request, true))
    }

    async fn find_join_request(
        &self,
        event_id: Uuid,
        requester_id: &str,
    ) -> Result<Option<crate::join_requests::CalendarJoinRequest>, rootcause::Report> {
        Ok(self
            .join_requests
            .lock()
            .unwrap()
            .iter()
            .find(|request| request.event_id == event_id && request.requester_id == requester_id)
            .cloned())
    }

    async fn list_pending_join_requests(
        &self,
        event_id: Uuid,
    ) -> Result<Vec<crate::join_requests::CalendarJoinRequest>, rootcause::Report> {
        Ok(self
            .join_requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| {
                request.event_id == event_id
                    && request.status == crate::join_requests::CalendarJoinRequestStatus::Pending
            })
            .cloned()
            .collect())
    }

    async fn get_join_request(
        &self,
        request_id: Uuid,
    ) -> Result<Option<crate::join_requests::CalendarJoinRequest>, rootcause::Report> {
        Ok(self
            .join_requests
            .lock()
            .unwrap()
            .iter()
            .find(|request| request.id == request_id)
            .cloned())
    }

    async fn resolve_join_request(
        &self,
        request_id: Uuid,
        status: crate::join_requests::CalendarJoinRequestStatus,
    ) -> Result<Option<crate::join_requests::CalendarJoinRequest>, rootcause::Report> {
        use crate::join_requests::CalendarJoinRequestStatus;
        let mut requests = self.join_requests.lock().unwrap();
        let Some(request) = requests.iter_mut().find(|request| {
            request.id == request_id
                && (request.status == CalendarJoinRequestStatus::Pending
                    || (status == CalendarJoinRequestStatus::Accepted
                        && request.status == CalendarJoinRequestStatus::Declined))
        }) else {
            return Ok(None);
        };
        request.status = status;
        Ok(Some(request.clone()))
    }

    async fn list_team_out_of_office(
        &self,
        _requester_id: &str,
        _range: OccurrenceRange,
        _limit: u16,
    ) -> Result<Vec<crate::models::TeamOutOfOffice>, rootcause::Report> {
        unreachable!()
    }

    async fn upsert_google_calendar(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _calendar: ProviderCalendar,
    ) -> Result<StoredGoogleCalendar, rootcause::Report> {
        unreachable!()
    }

    async fn commit_google_calendar_sync(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _sync: GoogleCalendarSyncSnapshot,
        _events_upserted: usize,
    ) -> Result<Vec<RetiredCalendarEvent>, rootcause::Report> {
        unreachable!()
    }

    async fn record_google_calendar_sync_error(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _calendar_id: Uuid,
        _kind: CalendarSyncFailure,
        _message: &str,
    ) -> Result<(), rootcause::Report> {
        unreachable!()
    }

    async fn record_watch_channel(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _calendar_id: Uuid,
        _channel: GoogleWatchChannel,
    ) -> Result<(), rootcause::Report> {
        unreachable!()
    }

    async fn record_watch_unsupported(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _calendar_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        unreachable!()
    }

    async fn find_watch_target(
        &self,
        _channel_id: &str,
        _resource_id: &str,
    ) -> Result<Option<Uuid>, rootcause::Report> {
        unreachable!()
    }

    async fn schedule_google_sync_for_link(
        &self,
        email_link_id: Uuid,
    ) -> Result<bool, rootcause::Report> {
        self.scheduled_syncs.lock().unwrap().push(email_link_id);
        Ok(true)
    }

    async fn reconcile_google_calendar_list(
        &self,
        _key: CalendarBackfillJobKey,
        _lease_token: Uuid,
        _account_id: Uuid,
        _calendar_ids: Vec<Uuid>,
    ) -> Result<Vec<RetiredCalendarEvent>, rootcause::Report> {
        unreachable!()
    }

    async fn get_event_mutation_target(
        &self,
        _requester_id: &str,
        _event_id: Uuid,
        calendar_id: Option<Uuid>,
    ) -> Result<Option<CalendarEventMutationTarget>, rootcause::Report> {
        if self.fail_owned_inboxes {
            return Err(rootcause::report!("owned inboxes unavailable"));
        }
        if let Some(copy) = self
            .copy_targets
            .iter()
            .find(|copy| Some(copy.calendar_id) == calendar_id)
        {
            return Ok(Some(copy.clone()));
        }
        Ok(self.mutation_target.clone())
    }

    async fn get_event_attendees(
        &self,
        _event_id: Uuid,
    ) -> Result<Vec<CalendarAttendee>, rootcause::Report> {
        Ok(self.stored_attendees.clone())
    }

    async fn get_occurrence_override_attendees(
        &self,
        _event_id: Uuid,
        _recurrence_id: &str,
    ) -> Result<Option<Vec<CalendarAttendee>>, rootcause::Report> {
        Ok(self.occurrence_override_attendees.clone())
    }

    async fn get_event_details(
        &self,
        _event_id: Uuid,
        occurrence_key: Option<&str>,
    ) -> Result<Option<EventDetails>, rootcause::Report> {
        self.details_requests
            .lock()
            .unwrap()
            .push(occurrence_key.map(str::to_string));
        Ok(self.event_details.clone())
    }

    async fn record_guest_policy(
        &self,
        event_id: Uuid,
        policy: GuestPolicy,
    ) -> Result<(), rootcause::Report> {
        self.recorded_guest_policies
            .lock()
            .unwrap()
            .push((event_id, policy));
        Ok(())
    }

    async fn get_creation_target(
        &self,
        _requester_id: &str,
        _email_link_id: Option<Uuid>,
        _calendar_id: Option<Uuid>,
    ) -> Result<Option<CalendarCreationTarget>, rootcause::Report> {
        if self.fail_owned_inboxes {
            return Err(rootcause::report!("owned inboxes unavailable"));
        }
        Ok(self.creation_target.clone())
    }

    async fn list_visible_calendars(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<crate::models::VisibleCalendar>, rootcause::Report> {
        if self.fail_list_visible {
            return Err(rootcause::report!("visible calendars unavailable"));
        }
        Ok(self.visible_calendars.clone())
    }

    async fn set_calendar_color(
        &self,
        _requester_id: &str,
        _calendar_id: Uuid,
        _color: Option<&crate::calendar_color::CalendarColor>,
    ) -> Result<crate::calendar_color::CalendarColorWrite, rootcause::Report> {
        Ok(self.calendar_color_write)
    }

    async fn time_zone_facts(
        &self,
        _requester_id: &str,
    ) -> Result<crate::time_zone::TimeZoneFacts, rootcause::Report> {
        Ok(crate::time_zone::TimeZoneFacts::default())
    }

    async fn set_time_zone_settings(
        &self,
        _requester_id: &str,
        _change: crate::time_zone::TimeZoneSettingsChange,
    ) -> Result<(), rootcause::Report> {
        unreachable!("mutations never change time zone settings")
    }

    async fn event_copies(
        &self,
        _event_ids: &[Uuid],
    ) -> Result<Vec<crate::labels::EventCopy>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn owned_inboxes(
        &self,
        _requester_id: &str,
    ) -> Result<Vec<OwnedInbox>, rootcause::Report> {
        if self.fail_owned_inboxes {
            return Err(rootcause::report!("owned inboxes unavailable"));
        }
        Ok(Vec::new())
    }

    async fn remove_provider_source(
        &self,
        account_id: Uuid,
        calendar_id: Uuid,
        provider_event_id: &str,
    ) -> Result<Vec<RetiredCalendarEvent>, rootcause::Report> {
        if self.fail_remove_source {
            return Err(rootcause::report!("the source could not be removed"));
        }
        self.removed_sources.lock().unwrap().push((
            account_id,
            calendar_id,
            provider_event_id.to_string(),
        ));
        Ok(self.retired_events.clone())
    }
}

#[derive(Clone)]
enum FakeProviderBehavior {
    Echo,
    Gone,
    OccurrenceGone,
    NotAttendee,
    Forbidden(GuestPolicy),
    GuestListHidden(GuestPolicy),
    Fail(CalendarProviderErrorKind),
}

#[derive(Clone)]
struct FakeProvider {
    behavior: FakeProviderBehavior,
    calls: Arc<Mutex<Vec<String>>>,
    rsvp_self_emails: Arc<Mutex<Vec<Vec<String>>>>,
    echo_attendees: Vec<CalendarAttendee>,
    echo_overrides: Vec<CalendarEventOverride>,
    echo_time: Option<EventTime>,
    created_drafts: Arc<Mutex<Vec<CalendarEventDraft>>>,
    updated_patches: Arc<Mutex<Vec<CalendarEventPatch>>>,
    invited_guests: Arc<Mutex<Vec<Vec<CalendarAttendeeInput>>>>,
    imported: Arc<Mutex<Vec<(String, crate::ics::EventSnapshot)>>>,
    invited_as: Arc<Mutex<Vec<Vec<String>>>>,
    /// Whether reading a copy back finds it gone.
    refresh_gone: bool,
    /// The id Google answers a change to a split series' recurrence with.
    series_replaced_by: Option<&'static str>,
    /// The title a copy read back still has because Google has yet to carry
    /// the write to it, with a provider stamp older than the write's.
    refresh_stale: Option<&'static str>,
}

impl FakeProvider {
    fn new(behavior: FakeProviderBehavior) -> Self {
        Self {
            behavior,
            calls: Arc::new(Mutex::new(Vec::new())),
            rsvp_self_emails: Arc::new(Mutex::new(Vec::new())),
            echo_attendees: Vec::new(),
            echo_overrides: Vec::new(),
            echo_time: None,
            created_drafts: Arc::new(Mutex::new(Vec::new())),
            updated_patches: Arc::new(Mutex::new(Vec::new())),
            invited_guests: Arc::new(Mutex::new(Vec::new())),
            imported: Arc::new(Mutex::new(Vec::new())),
            invited_as: Arc::new(Mutex::new(Vec::new())),
            refresh_gone: false,
            series_replaced_by: None,
            refresh_stale: None,
        }
    }

    /// A series echo, which names the master it was read from.
    fn series_echo(
        &self,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
    ) -> CalendarEventUpsert {
        let mut upsert = self.echo(target);
        upsert.source.details_mut().provider_event_id = master_provider_event_id.to_string();
        upsert
    }

    fn echo(&self, target: &ProviderCalendarTarget) -> CalendarEventUpsert {
        let mut upsert = echo_upsert(&target.owner_id);
        if target.provider == CalendarProvider::Outlook {
            upsert.source = match upsert.source {
                CalendarEventSource::Google(source) | CalendarEventSource::Outlook(source) => {
                    CalendarEventSource::Outlook(source)
                }
            };
        }
        upsert.source.details_mut().email_link_id = target.email_link_id;
        upsert.source.details_mut().calendar_id = target.calendar_id;
        upsert.event.attendees = self.echo_attendees.clone();
        upsert.overrides = self.echo_overrides.clone();
        if let Some(time) = &self.echo_time {
            upsert.event.time = time.clone();
            for occurrence in &mut upsert.occurrences {
                occurrence.time = time.clone();
            }
        }
        upsert
    }

    fn fail(&self) -> Option<CalendarProviderError> {
        match &self.behavior {
            FakeProviderBehavior::Fail(kind) => {
                Some(CalendarProviderError::new(*kind, "provider says no"))
            }
            _ => None,
        }
    }
}

impl CalendarMutationProvider for FakeProvider {
    async fn create_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        draft: &CalendarEventDraft,
    ) -> Result<CalendarEventUpsert, CalendarProviderError> {
        self.calls.lock().unwrap().push("create".to_string());
        self.created_drafts.lock().unwrap().push(draft.clone());
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(self.echo(target))
    }

    async fn update_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        provider_event_id: &str,
        patch: &CalendarEventPatch,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("update:{provider_event_id}"));
        self.updated_patches.lock().unwrap().push(patch.clone());
        if let Some(error) = self.fail() {
            return Err(error);
        }
        if matches!(self.behavior, FakeProviderBehavior::Gone) {
            return Ok(None);
        }
        Ok(Some(self.series_echo(
            target,
            self.series_replaced_by.unwrap_or(provider_event_id),
        )))
    }

    async fn update_event_instance(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
        patch: &CalendarEventPatch,
    ) -> Result<ProviderInstanceUpdateOutcome, CalendarProviderError> {
        self.calls.lock().unwrap().push(format!(
            "instance-update:{master_provider_event_id}:{original_start}"
        ));
        self.updated_patches.lock().unwrap().push(patch.clone());
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderInstanceUpdateOutcome::SeriesGone,
            FakeProviderBehavior::OccurrenceGone => {
                ProviderInstanceUpdateOutcome::OccurrenceGone(Box::new(self.echo(target)))
            }
            _ => ProviderInstanceUpdateOutcome::Applied(Box::new(self.echo(target))),
        })
    }

    async fn refresh_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
    ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
        self.calls.lock().unwrap().push(format!(
            "refresh:{}:{master_provider_event_id}",
            target.provider_calendar_id
        ));
        if self.refresh_gone {
            return Ok(None);
        }
        let mut copy = self.echo(target);
        if let Some(title) = self.refresh_stale {
            copy.event.title = title.to_string();
            copy.event.attendees = Vec::new();
            copy.event.updated_at -= Duration::hours(1);
        }
        Ok(Some(copy))
    }

    async fn delete_event(
        &self,
        _access_token: &str,
        _target: &ProviderCalendarTarget,
        provider_event_id: &str,
    ) -> Result<(), CalendarProviderError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("delete:{provider_event_id}"));
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(())
    }

    async fn add_attendees(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        actor: &ActorInboxes,
        guests: &[CalendarAttendeeInput],
        scope: &CalendarUpdateScope,
    ) -> Result<ProviderInviteOutcome, CalendarProviderError> {
        self.invited_as
            .lock()
            .unwrap()
            .push(actor.iter().map(str::to_string).collect());
        let scope = match scope {
            CalendarUpdateScope::All => "all".to_string(),
            CalendarUpdateScope::ThisEvent { recurrence_id } => format!("this:{recurrence_id}"),
        };
        self.calls
            .lock()
            .unwrap()
            .push(format!("invite:{master_provider_event_id}:{scope}"));
        self.invited_guests.lock().unwrap().push(guests.to_vec());
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderInviteOutcome::Gone,
            FakeProviderBehavior::OccurrenceGone => {
                ProviderInviteOutcome::OccurrenceGone(Box::new(self.echo(target)))
            }
            FakeProviderBehavior::NotAttendee => ProviderInviteOutcome::NotAttendee,
            FakeProviderBehavior::Forbidden(policy) => ProviderInviteOutcome::Forbidden(policy),
            FakeProviderBehavior::GuestListHidden(policy) => {
                ProviderInviteOutcome::GuestListHidden(policy)
            }
            _ => ProviderInviteOutcome::Applied(Box::new(self.echo(target))),
        })
    }

    async fn import_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        source: &crate::ics::EventSnapshot,
    ) -> Result<ProviderImportOutcome, CalendarProviderError> {
        self.calls.lock().unwrap().push("import".to_string());
        self.imported
            .lock()
            .unwrap()
            .push((target.provider_calendar_id.clone(), source.clone()));
        if let Some(error) = self.fail() {
            return Err(error);
        }
        // `Gone` stands for Google already holding the meeting's UID, and
        // `Forbidden` for Google refusing the import.
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderImportOutcome::AlreadyHeld,
            FakeProviderBehavior::Forbidden(_) => {
                ProviderImportOutcome::Refused(CalendarProviderError::new(
                    CalendarProviderErrorKind::Permanent,
                    "The owner of the calendar must either be the organizer or an attendee of \
                     an event that is imported. (reasons: participantIsNeitherOrganizerNorAttendee)",
                ))
            }
            _ => ProviderImportOutcome::Imported(Box::new(self.echo(target))),
        })
    }

    async fn stop_watch_channel(
        &self,
        _access_token: &str,
        _email_link_id: Uuid,
        channel_id: &str,
        resource_id: &str,
    ) -> Result<(), CalendarProviderError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("stop:{channel_id}:{resource_id}"));
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(())
    }

    async fn delete_event_instance(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        self.calls.lock().unwrap().push(format!(
            "instance:{master_provider_event_id}:{original_start}"
        ));
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderSeriesMutationOutcome::Gone,
            _ => ProviderSeriesMutationOutcome::Applied(Box::new(
                self.series_echo(target, master_provider_event_id),
            )),
        })
    }

    async fn truncate_recurring_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        original_start: &str,
    ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
        self.calls.lock().unwrap().push(format!(
            "truncate:{master_provider_event_id}:{original_start}"
        ));
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderSeriesMutationOutcome::SeriesDeleted,
            _ => ProviderSeriesMutationOutcome::Applied(Box::new(self.series_echo(
                target,
                self.series_replaced_by.unwrap_or(master_provider_event_id),
            ))),
        })
    }

    async fn rsvp_event(
        &self,
        _access_token: &str,
        target: &ProviderCalendarTarget,
        master_provider_event_id: &str,
        _stand_in_provider_event_id: Option<&str>,
        actor: &ActorInboxes,
        _response: AttendeeResponseStatus,
        scope: &CalendarRsvpScope,
    ) -> Result<ProviderRsvpOutcome, CalendarProviderError> {
        let scope = match scope {
            CalendarRsvpScope::All => "all".to_string(),
            CalendarRsvpScope::ThisEvent { recurrence_id } => format!("this:{recurrence_id}"),
        };
        self.calls
            .lock()
            .unwrap()
            .push(format!("rsvp:{master_provider_event_id}:{scope}"));
        self.rsvp_self_emails
            .lock()
            .unwrap()
            .push(actor.iter().map(str::to_string).collect());
        if let Some(error) = self.fail() {
            return Err(error);
        }
        Ok(match self.behavior {
            FakeProviderBehavior::Gone => ProviderRsvpOutcome::Gone,
            FakeProviderBehavior::NotAttendee => ProviderRsvpOutcome::NotAttendee,
            _ => ProviderRsvpOutcome::Applied(Box::new(self.echo(target))),
        })
    }
}

#[derive(Clone)]
struct FakeTokens {
    error: Option<fn() -> CalendarTokenError>,
}

impl FakeTokens {
    fn ok() -> Self {
        Self { error: None }
    }

    fn reauth() -> Self {
        Self {
            error: Some(|| CalendarTokenError::ReauthRequired("grant revoked".to_string())),
        }
    }
}

impl CalendarAccessTokenProvider for FakeTokens {
    async fn fetch_access_token(
        &self,
        _identity: &CalendarLinkTokenIdentity,
    ) -> Result<String, CalendarTokenError> {
        match self.error {
            Some(make_error) => Err(make_error()),
            None => Ok("access-token".to_string()),
        }
    }
}

/// One event captured off the broker.
#[derive(Clone, Debug)]
struct PublishedEvent {
    topic: &'static str,
    key: String,
    payload: serde_json::Value,
}

/// Records the calendar events a mutation published to the broker.
#[derive(Clone, Default)]
struct RecordingEventBroker {
    published: Arc<Mutex<Vec<PublishedEvent>>>,
    fail: bool,
}

impl RecordingEventBroker {
    fn failing() -> Self {
        Self {
            published: Default::default(),
            fail: true,
        }
    }

    fn published(&self) -> Vec<PublishedEvent> {
        self.published.lock().expect("broker lock").clone()
    }
}

impl macro_event_broker_core::MacroEventBroker for RecordingEventBroker {
    fn send_event<E: macro_event_broker_core::MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<
        tokio::task::JoinHandle<Result<(), macro_event_broker_core::EventBrokerError>>,
        macro_event_broker_core::EventBrokerError,
    > {
        if self.fail {
            return Err(macro_event_broker_core::EventBrokerError::Publish(
                "test failure".to_string(),
            ));
        }
        self.published
            .lock()
            .expect("broker lock")
            .push(PublishedEvent {
                topic: event.topic(),
                key: event.key().to_string(),
                payload: serde_json::to_value(event.event())?,
            });
        Ok(tokio::spawn(async { Ok(()) }))
    }
}

/// Records every viewer refresh nudge the service emits.
#[derive(Clone, Default)]
struct RecordingRefreshNotifier {
    notified: Arc<Mutex<Vec<(String, Uuid, bool)>>>,
    /// `(requester, event)` of every requester told of an answer.
    answered_requesters: Arc<Mutex<Vec<(String, Uuid)>>>,
    /// Join requests whose stored status each nudge records in `seen_statuses`.
    join_requests: Arc<Mutex<Vec<crate::join_requests::CalendarJoinRequest>>>,
    /// Status of each of `join_requests` as every nudge went out.
    seen_statuses: Arc<Mutex<Vec<crate::join_requests::CalendarJoinRequestStatus>>>,
}

impl CalendarRefreshNotifier for RecordingRefreshNotifier {
    async fn calendar_changed(&self, owner_id: &str, email_link_id: Uuid, team_ooo_changed: bool) {
        self.notified.lock().expect("notifier lock").push((
            owner_id.to_string(),
            email_link_id,
            team_ooo_changed,
        ));
        let statuses = self.join_requests.lock().unwrap();
        self.seen_statuses
            .lock()
            .unwrap()
            .extend(statuses.iter().map(|request| request.status));
    }

    async fn join_request_answered(&self, requester_id: &str, event_id: Uuid) {
        self.answered_requesters
            .lock()
            .expect("notifier lock")
            .push((requester_id.to_string(), event_id));
    }
}

type TestMutationService = CalendarMutationServiceImpl<
    FakeRepo,
    FakeProvider,
    FakeTokens,
    RecordingEventBroker,
    RecordingRefreshNotifier,
>;

fn service(repo: FakeRepo, provider: FakeProvider, tokens: FakeTokens) -> TestMutationService {
    service_with_broker(repo, provider, tokens, RecordingEventBroker::default())
}

fn service_with_broker(
    repo: FakeRepo,
    provider: FakeProvider,
    tokens: FakeTokens,
    broker: RecordingEventBroker,
) -> TestMutationService {
    CalendarMutationServiceImpl::new(
        repo,
        provider,
        tokens,
        broker,
        RecordingRefreshNotifier::default(),
    )
}

fn service_with_refresh(
    repo: FakeRepo,
    provider: FakeProvider,
    tokens: FakeTokens,
    refresh: RecordingRefreshNotifier,
) -> TestMutationService {
    CalendarMutationServiceImpl::new(
        repo,
        provider,
        tokens,
        RecordingEventBroker::default(),
        refresh,
    )
}

#[tokio::test]
async fn create_requires_a_writable_calendar() {
    let missing = service(
        FakeRepo::default(),
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    assert!(matches!(
        missing
            .create_event("macro|user", None, None, draft())
            .await,
        Err(CalendarMutationError::NoWritableCalendar)
    ));

    let read_only = service(
        FakeRepo {
            creation_target: Some(creation_target(true)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    assert!(matches!(
        read_only
            .create_event("macro|user", None, None, draft())
            .await,
        Err(CalendarMutationError::ReadOnly)
    ));
}

#[tokio::test]
async fn create_persists_the_provider_echo_and_returns_the_applied_id() {
    let applied_id = Uuid::now_v7();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        persisted_event_id: Some(applied_id),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let created = service(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    assert_eq!(created.id, applied_id);
    assert_eq!(upserts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn create_does_not_write_when_inbox_lookup_fails() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        fail_owned_inboxes: true,
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();

    let error = service(repo, provider, FakeTokens::ok())
        .create_event("macro|user", None, None, draft())
        .await
        .unwrap_err();

    assert!(matches!(error, CalendarMutationError::Retryable(_)));
    assert!(calls.lock().unwrap().is_empty());
    assert!(upserts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_returned_echo_marks_the_copys_inbox_as_self() {
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.echo_attendees = vec![
        echo_attendee("jacob@example.com", true),
        echo_attendee("jackson@example.com", false),
    ];
    let created = service(
        FakeRepo {
            creation_target: Some(CalendarCreationTarget {
                actor: ActorInboxes::from_owned(vec![owned(SELF_LINK, "jackson@example.com")]),
                ..creation_target(false)
            }),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    assert!(!created.attendees[0].is_self);
    assert!(created.attendees[1].is_self);
}

#[tokio::test]
async fn create_publishes_created_when_the_row_was_inserted() {
    let applied_id = Uuid::now_v7();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        persisted_event_id: Some(applied_id),
        write_change: CalendarEventChange::Created,
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    let published = broker.published();
    assert_eq!(published.len(), 1);
    let event = &published[0];
    assert_eq!(event.topic, "macro.calendar");
    // Keyed by entity id: the consumer shards on the key, so every change to
    // one event must land on one partition to stay ordered.
    assert_eq!(event.key, applied_id.to_string());
    let metadata = &event.payload["calendar_event.created"];
    // The applied entity id, not the draft's — consumers read what persisted.
    assert_eq!(metadata["event_id"], serde_json::json!(applied_id));
    assert_eq!(
        metadata["owner_id"],
        serde_json::json!("macro|self@example.com")
    );
    assert_eq!(event.payload["schema_version"], serde_json::json!(1));
}

#[tokio::test]
async fn an_idempotent_create_that_hits_the_conflict_path_publishes_updated() {
    // The variant reports what happened to the row, not what the caller asked
    // for: replaying a create lands on the upsert's DO UPDATE.
    let applied_id = Uuid::now_v7();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        persisted_event_id: Some(applied_id),
        write_change: CalendarEventChange::Updated,
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    let published = broker.published();
    assert_eq!(published.len(), 1);
    assert!(
        published[0].payload.get("calendar_event.updated").is_some(),
        "expected an updated event, got {:?}",
        published[0].payload
    );
}

#[tokio::test]
async fn a_write_that_changed_nothing_publishes_nothing() {
    // The upsert skips identical projections and rejects stale sequences.
    // Publishing those would flood the topic on a full provider snapshot.
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        persisted_event_id: Some(Uuid::now_v7()),
        write_change: CalendarEventChange::Unchanged,
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    assert!(
        broker.published().is_empty(),
        "an unchanged row must stay off the topic"
    );
}

#[tokio::test]
async fn a_persisted_mutation_nudges_the_links_calendar_viewers() {
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        write_change: CalendarEventChange::Updated,
        ..FakeRepo::default()
    };
    let refresh = RecordingRefreshNotifier::default();
    service_with_refresh(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        refresh.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    let notified = refresh.notified.lock().expect("notifier lock").clone();
    assert_eq!(notified.len(), 1);
    assert_eq!(notified[0].0, "macro|self@example.com");
    assert!(
        !notified[0].2,
        "ordinary event edits preserve cached OOO rows"
    );
}

#[tokio::test]
async fn a_policy_reaching_guest_copies_nudges_their_viewers() {
    let guest_link = Uuid::now_v7();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        write_change: CalendarEventChange::Updated,
        aligned_copies: vec![crate::models::AlignedGuestCopy {
            event_id: Uuid::now_v7(),
            owner_id: "macro|guest@example.com".into(),
            email_link_id: guest_link,
        }],
        ..FakeRepo::default()
    };
    let refresh = RecordingRefreshNotifier::default();
    service_with_refresh(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        refresh.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    let notified = refresh.notified.lock().expect("notifier lock").clone();
    assert!(
        notified.contains(&("macro|guest@example.com".to_string(), guest_link, false)),
        "{notified:?}"
    );
}

#[tokio::test]
async fn a_write_that_changed_nothing_sends_no_refresh_nudge() {
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        write_change: CalendarEventChange::Unchanged,
        ..FakeRepo::default()
    };
    let refresh = RecordingRefreshNotifier::default();
    service_with_refresh(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        refresh.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    assert!(refresh.notified.lock().expect("notifier lock").is_empty());
}

#[tokio::test]
async fn deleting_clears_team_ooo_rows_only_for_an_out_of_office_event() {
    for out_of_office in [false, true] {
        let event_id = Uuid::now_v7();
        let repo = FakeRepo {
            mutation_target: Some(mutation_target(false)),
            retired_events: vec![RetiredCalendarEvent {
                event_id,
                owner_id: "macro|owner".to_string(),
                deleted: true,
                team_ooo_changed: out_of_office,
            }],
            ..FakeRepo::default()
        };
        let refresh = RecordingRefreshNotifier::default();
        service_with_refresh(
            repo,
            FakeProvider::new(FakeProviderBehavior::Echo),
            FakeTokens::ok(),
            refresh.clone(),
        )
        .delete_event("macro|user", event_id, None, CalendarDeletionScope::All)
        .await
        .unwrap();

        let notified = refresh.notified.lock().expect("notifier lock").clone();
        assert_eq!(notified.len(), 1);
        assert_eq!(notified[0].2, out_of_office);
    }
}

/// An Outlook copy's write is announced by the projection relay, which
/// publishes the outbox row the write queued a relay round later, to the
/// calendar topic and to the inbox's viewers. Fails while the mutation path
/// publishes or nudges too, which reached each of them twice. The guest copies
/// a write aligns are Google copies, which no relay announces, so they still
/// hear it from here.
#[tokio::test]
async fn an_outlook_write_leaves_its_announcements_to_the_projection_relay() {
    let guest_link = Uuid::now_v7();
    let mut creation = creation_target(false);
    creation.token_identity.provider = CalendarProvider::Outlook;
    let repo = FakeRepo {
        creation_target: Some(creation),
        write_change: CalendarEventChange::Updated,
        aligned_copies: vec![crate::models::AlignedGuestCopy {
            event_id: Uuid::now_v7(),
            owner_id: "macro|guest@example.com".into(),
            email_link_id: guest_link,
        }],
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    let refresh = RecordingRefreshNotifier::default();
    CalendarMutationServiceImpl::new(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
        refresh.clone(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    assert_eq!(
        refresh.notified.lock().expect("notifier lock").clone(),
        vec![("macro|guest@example.com".to_string(), guest_link, false)]
    );
    assert!(broker.published().is_empty(), "{:?}", broker.published());
}

/// Deleting an Outlook event queues its outbox row, so the relay publishes
/// the deletion and refreshes its viewers; the mutation path stays quiet.
/// Fails while it publishes or nudges too.
#[tokio::test]
async fn deleting_an_outlook_event_leaves_its_announcements_to_the_projection_relay() {
    let event_id = Uuid::now_v7();
    let mut target = mutation_target(false);
    target.token_identity.provider = CalendarProvider::Outlook;
    let repo = FakeRepo {
        mutation_target: Some(target),
        retired_events: vec![RetiredCalendarEvent {
            event_id,
            owner_id: "macro|owner".to_string(),
            deleted: true,
            team_ooo_changed: true,
        }],
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    let refresh = RecordingRefreshNotifier::default();
    CalendarMutationServiceImpl::new(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
        refresh.clone(),
    )
    .delete_event("macro|user", event_id, None, CalendarDeletionScope::All)
    .await
    .unwrap();

    assert!(refresh.notified.lock().expect("notifier lock").is_empty());
    assert!(broker.published().is_empty(), "{:?}", broker.published());
}

#[tokio::test]
async fn deleting_a_series_publishes_deleted_per_removed_event() {
    // Retiring a recurring master's source also retires its expanded
    // instances, so every affected event announces its own fate — not just
    // the one the caller named.
    let master = Uuid::now_v7();
    let instance = Uuid::now_v7();
    let survivor = Uuid::now_v7();
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        retired_events: vec![
            RetiredCalendarEvent {
                event_id: master,
                owner_id: "macro|owner".to_string(),
                deleted: true,
                team_ooo_changed: false,
            },
            RetiredCalendarEvent {
                event_id: instance,
                owner_id: "macro|owner".to_string(),
                deleted: true,
                team_ooo_changed: false,
            },
            // Still backed by another source, so the row was rewritten.
            RetiredCalendarEvent {
                event_id: survivor,
                owner_id: "macro|owner".to_string(),
                deleted: false,
                team_ooo_changed: false,
            },
        ],
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    )
    .delete_event("macro|user", master, None, CalendarDeletionScope::All)
    .await
    .unwrap();

    let published = broker.published();
    assert_eq!(published.len(), 3, "one event per affected entity");
    let variants: Vec<(String, &'static str)> = published
        .iter()
        .map(|event| {
            let variant = if event.payload.get("calendar_event.deleted").is_some() {
                "deleted"
            } else if event.payload.get("calendar_event.updated").is_some() {
                "updated"
            } else {
                "other"
            };
            (event.key.clone(), variant)
        })
        .collect();
    assert_eq!(
        variants,
        vec![
            (master.to_string(), "deleted"),
            (instance.to_string(), "deleted"),
            // A surviving row is an update, not a deletion.
            (survivor.to_string(), "updated"),
        ]
    );
}

#[tokio::test]
async fn a_failed_publish_does_not_fail_the_mutation() {
    // Google and the local projection are already updated by this point, so a
    // broker failure must cost index freshness rather than the write. The
    // search backfill re-enumerates from Postgres to recover.
    let applied_id = Uuid::now_v7();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        persisted_event_id: Some(applied_id),
        ..FakeRepo::default()
    };
    let created = service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        RecordingEventBroker::failing(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .expect("a publish failure must not fail the mutation");

    assert_eq!(created.id, applied_id);
}

#[tokio::test]
async fn a_rejected_mutation_publishes_nothing() {
    let broker = RecordingEventBroker::default();
    let svc = service_with_broker(
        FakeRepo::default(),
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    );
    assert!(
        svc.create_event("macro|user", None, None, draft())
            .await
            .is_err()
    );
    assert!(
        broker.published().is_empty(),
        "nothing persisted, so nothing to announce"
    );
}

#[tokio::test]
async fn create_includes_the_calendar_inbox_as_an_accepted_guest() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let drafts = provider.created_drafts.clone();
    service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            persisted_event_id: Some(Uuid::now_v7()),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .create_event("macro|user", None, None, draft())
    .await
    .unwrap();

    let sent = drafts.lock().unwrap();
    assert_eq!(sent.len(), 1);
    let organizer = sent[0]
        .attendees
        .iter()
        .find(|attendee| attendee.email.eq_ignore_ascii_case("self@example.com"))
        .expect("the creation-target inbox must be on the guest list");
    assert_eq!(
        organizer.response_status,
        Some(AttendeeResponseStatus::Accepted)
    );
    assert!(!organizer.is_optional);
    assert!(
        sent[0]
            .attendees
            .iter()
            .any(|attendee| attendee.email == "guest@example.com"),
        "invited guests must still be sent"
    );
}

#[tokio::test]
async fn create_does_not_duplicate_an_organizer_already_on_the_guest_list() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let drafts = provider.created_drafts.clone();
    let mut already_listed = draft();
    already_listed.attendees.push(CalendarAttendeeInput {
        email: "Self@example.com".to_string(),
        is_optional: true,
        response_status: None,
    });
    service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            persisted_event_id: Some(Uuid::now_v7()),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .create_event("macro|user", None, None, already_listed)
    .await
    .unwrap();

    let sent = drafts.lock().unwrap();
    let organizers: Vec<_> = sent[0]
        .attendees
        .iter()
        .filter(|attendee| attendee.email.eq_ignore_ascii_case("self@example.com"))
        .collect();
    assert_eq!(organizers.len(), 1);
    assert_eq!(
        organizers[0].response_status,
        Some(AttendeeResponseStatus::Accepted)
    );
}

#[tokio::test]
async fn create_collapses_duplicate_organizer_rows() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let drafts = provider.created_drafts.clone();
    let mut listed = draft();
    listed.attendees.push(CalendarAttendeeInput {
        email: "Self@example.com".to_string(),
        is_optional: true,
        response_status: None,
    });
    listed.attendees.push(CalendarAttendeeInput {
        email: "self@EXAMPLE.com".to_string(),
        is_optional: false,
        response_status: Some(AttendeeResponseStatus::NeedsAction),
    });
    service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            persisted_event_id: Some(Uuid::now_v7()),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .create_event("macro|user", None, None, listed)
    .await
    .unwrap();

    let sent = drafts.lock().unwrap();
    let organizers: Vec<_> = sent[0]
        .attendees
        .iter()
        .filter(|attendee| attendee.email.eq_ignore_ascii_case("self@example.com"))
        .collect();
    assert_eq!(organizers.len(), 1);
    assert_eq!(
        organizers[0].response_status,
        Some(AttendeeResponseStatus::Accepted)
    );
    assert!(
        sent[0]
            .attendees
            .iter()
            .any(|attendee| attendee.email == "guest@example.com")
    );
}

#[tokio::test]
async fn create_rejects_invalid_input_before_reaching_the_provider() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let svc = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    );

    let mut inverted = draft();
    let starts_at = Utc.with_ymd_and_hms(2026, 8, 6, 14, 0, 0).unwrap();
    inverted.time = EventTime::Timed {
        starts_at,
        ends_at: starts_at - Duration::hours(1),
        time_zone: None,
    };
    assert!(matches!(
        svc.create_event("macro|user", None, None, inverted).await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let point = EventTime::Timed {
        starts_at,
        ends_at: starts_at,
        time_zone: None,
    };
    let mut point_draft = draft();
    point_draft.time = point.clone();
    assert!(matches!(
        svc.create_event("macro|user", None, None, point_draft)
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));
    assert!(matches!(
        svc.update_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarEventPatch {
                time: Some(point),
                ..Default::default()
            },
            CalendarUpdateScope::All
        )
        .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let mut bad_email = draft();
    bad_email.attendees[0].email = "not-an-email".to_string();
    assert!(matches!(
        svc.create_event("macro|user", None, None, bad_email).await,
        Err(CalendarMutationError::InvalidInput(_))
    ));
    assert!(calls.lock().unwrap().is_empty());
}

fn out_of_office_draft() -> CalendarEventDraft {
    CalendarEventDraft {
        attendees: Vec::new(),
        out_of_office: Some(OutOfOfficeProperties {
            auto_decline_mode: OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations,
            decline_message: Some("Out".to_string()),
        }),
        ..draft()
    }
}

#[tokio::test]
async fn create_out_of_office_forwards_the_type_and_adds_no_organizer_guest() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let drafts = provider.created_drafts.clone();
    let repo = FakeRepo {
        creation_target: Some(creation_target(false)),
        ..FakeRepo::default()
    };

    service(repo, provider, FakeTokens::ok())
        .create_event("macro|user", None, None, out_of_office_draft())
        .await
        .unwrap();

    let sent = drafts.lock().unwrap();
    let sent = sent.first().expect("one create call");
    assert!(sent.out_of_office.is_some());
    // An out-of-office event carries no attendees, so the organizer is never
    // injected as a guest the way a regular event's is.
    assert!(sent.attendees.is_empty());
}

#[tokio::test]
async fn create_out_of_office_rejects_a_non_primary_calendar_before_the_provider() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let svc = service(
        FakeRepo {
            creation_target: Some(CalendarCreationTarget {
                is_primary: false,
                ..creation_target(false)
            }),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    );

    assert!(matches!(
        svc.create_event("macro|user", None, None, out_of_office_draft())
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_out_of_office_rejects_all_day_spans_and_attendees() {
    let all_day = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    let mut all_day_draft = out_of_office_draft();
    all_day_draft.time = EventTime::AllDay {
        start_date: chrono::NaiveDate::from_ymd_opt(2026, 8, 6).unwrap(),
        end_date: chrono::NaiveDate::from_ymd_opt(2026, 8, 7).unwrap(),
    };
    assert!(matches!(
        all_day
            .create_event("macro|user", None, None, all_day_draft)
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let with_guest = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    let mut guest_draft = out_of_office_draft();
    guest_draft.attendees = vec![CalendarAttendeeInput {
        email: "guest@example.com".to_string(),
        is_optional: false,
        response_status: None,
    }];
    assert!(matches!(
        with_guest
            .create_event("macro|user", None, None, guest_draft)
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let with_conference = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    let mut conference_draft = out_of_office_draft();
    conference_draft.conference = Some(ConferenceChange::GoogleMeet);
    assert!(matches!(
        with_conference
            .create_event("macro|user", None, None, conference_draft)
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let with_description = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    let mut description_draft = out_of_office_draft();
    description_draft.description = Some("Back Monday".to_string());
    assert!(matches!(
        with_description
            .create_event("macro|user", None, None, description_draft)
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn imported_point_accepts_metadata_and_rsvp_provider_echoes() {
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let starts_at = Utc.with_ymd_and_hms(2026, 8, 6, 14, 0, 0).unwrap();
    let point = EventTime::Timed {
        starts_at,
        ends_at: starts_at,
        time_zone: Some("UTC".to_owned()),
    };
    provider.echo_time = Some(point.clone());
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let service = service(repo, provider, FakeTokens::ok());
    service
        .update_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarEventPatch {
                title: Some("Renamed point".to_owned()),
                ..CalendarEventPatch::default()
            },
            CalendarUpdateScope::All,
        )
        .await
        .unwrap();
    service
        .respond_to_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            AttendeeResponseStatus::Accepted,
            CalendarRsvpScope::All,
            None,
        )
        .await
        .unwrap();
    let writes = upserts.lock().unwrap();
    assert_eq!(writes.len(), 2);
    assert!(writes.iter().all(|upsert| upsert.event.time == point));
}

#[tokio::test]
async fn update_validates_lookup_policy_and_addresses_the_series_master() {
    let empty_patch = service(
        FakeRepo::default(),
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    assert!(matches!(
        empty_patch
            .update_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                CalendarEventPatch::default(),
                CalendarUpdateScope::All,
            )
            .await,
        Err(CalendarMutationError::InvalidInput(_))
    ));

    let patch = CalendarEventPatch {
        title: Some("Renamed".to_string()),
        ..CalendarEventPatch::default()
    };

    let not_found = service(
        FakeRepo::default(),
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    assert!(matches!(
        not_found
            .update_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                patch.clone(),
                CalendarUpdateScope::All,
            )
            .await,
        Err(CalendarMutationError::NotFound)
    ));

    let read_only = service(
        FakeRepo {
            mutation_target: Some(mutation_target(true)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    );
    assert!(matches!(
        read_only
            .update_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                patch.clone(),
                CalendarUpdateScope::All,
            )
            .await,
        Err(CalendarMutationError::ReadOnly)
    ));

    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        patch,
        CalendarUpdateScope::All,
    )
    .await
    .unwrap();
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["update:master-id"],
        "instance-backed targets patch their recurring master"
    );
}

#[test]
fn preserving_retained_attendee_state_carries_rsvp_and_optional_forward() {
    let stored = vec![
        CalendarAttendee {
            email: "teo@example.com".to_string(),
            display_name: None,
            response_status: AttendeeResponseStatus::Accepted,
            is_organizer: false,
            is_optional: true,
            is_self: false,
            comment: None,
        },
        echo_attendee("ada@example.com", false),
    ];
    let mut attendees = vec![
        // Retained guest resent bare: keep the stored RSVP and optional flag,
        // matched case-insensitively.
        CalendarAttendeeInput {
            email: "TEO@example.com".to_string(),
            is_optional: false,
            response_status: None,
        },
        // Retained guest the caller explicitly re-answers: the caller wins.
        CalendarAttendeeInput {
            email: "ada@example.com".to_string(),
            is_optional: false,
            response_status: Some(AttendeeResponseStatus::Declined),
        },
        // Brand-new invite: no stored state, stays a fresh needs_action.
        CalendarAttendeeInput {
            email: "new@example.com".to_string(),
            is_optional: false,
            response_status: None,
        },
    ];

    preserve_retained_attendee_state(&mut attendees, &stored);

    assert_eq!(
        attendees[0].response_status,
        Some(AttendeeResponseStatus::Accepted)
    );
    assert!(attendees[0].is_optional);
    assert_eq!(
        attendees[1].response_status,
        Some(AttendeeResponseStatus::Declined)
    );
    assert_eq!(attendees[2].response_status, None);
    assert!(!attendees[2].is_optional);
}

#[tokio::test]
async fn updating_attendees_carries_retained_guests_rsvp_through_to_the_provider() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let patches = provider.updated_patches.clone();
    let mut accepted = echo_attendee("teo@example.com", false);
    accepted.response_status = AttendeeResponseStatus::Accepted;

    service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            stored_attendees: vec![accepted],
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            attendees: Some(vec![
                CalendarAttendeeInput {
                    email: "teo@example.com".to_string(),
                    is_optional: false,
                    response_status: None,
                },
                CalendarAttendeeInput {
                    email: "ada@example.com".to_string(),
                    is_optional: false,
                    response_status: None,
                },
            ]),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::All,
    )
    .await
    .unwrap();

    let sent = patches.lock().unwrap();
    let attendees = sent[0].attendees.as_ref().expect("attendees forwarded");
    assert_eq!(attendees[0].email, "teo@example.com");
    assert_eq!(
        attendees[0].response_status,
        Some(AttendeeResponseStatus::Accepted),
        "a retained guest keeps their RSVP instead of resetting to needs_action"
    );
    assert_eq!(attendees[1].email, "ada@example.com");
    assert_eq!(
        attendees[1].response_status, None,
        "a newly invited guest carries no prior RSVP"
    );
}

#[tokio::test]
async fn occurrence_scoped_attendee_update_prefers_the_occurrence_rsvp_over_the_series() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let patches = provider.updated_patches.clone();

    let mut series = echo_attendee("teo@example.com", false);
    series.response_status = AttendeeResponseStatus::Accepted;
    let mut occurrence = echo_attendee("teo@example.com", false);
    occurrence.response_status = AttendeeResponseStatus::Declined;

    service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            stored_attendees: vec![series],
            occurrence_override_attendees: Some(vec![occurrence]),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            attendees: Some(vec![CalendarAttendeeInput {
                email: "teo@example.com".to_string(),
                is_optional: false,
                response_status: None,
            }]),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::ThisEvent {
            recurrence_id: "2026-08-18T20:00:00+00:00".to_string(),
        },
    )
    .await
    .unwrap();

    let sent = patches.lock().unwrap();
    let attendees = sent[0].attendees.as_ref().expect("attendees forwarded");
    assert_eq!(
        attendees[0].response_status,
        Some(AttendeeResponseStatus::Declined),
        "an occurrence-scoped edit keeps the guest's per-instance RSVP, not the series status"
    );
}

fn echo_override(
    recurrence_id: &str,
    attendees: Option<Vec<CalendarAttendee>>,
) -> CalendarEventOverride {
    let original_start = Utc.with_ymd_and_hms(2026, 8, 18, 20, 0, 0).unwrap();
    CalendarEventOverride {
        reminders: None,
        automatic_decline: None,
        visibility: None,
        transparency: None,
        sequence: None,
        source_updated_at: None,
        recurrence_id: recurrence_id.to_string(),
        original_time: EventStart::Timed(original_start),
        time: EventTime::Timed {
            starts_at: original_start + Duration::hours(1),
            ends_at: original_start + Duration::hours(2),
            time_zone: None,
        },
        title: Some("Renamed occurrence".to_string()),
        description: Some("Only this occurrence changed".to_string()),
        location: None,
        color_id: None,
        status: Some(EventStatus::Tentative),
        attendees,
    }
}

#[test]
fn occurrence_override_preserves_reminders_and_privacy_together() {
    let mut event = echo_upsert("macro|user").event;
    let mut occurrence = echo_override("2026-08-18T20:00:00+00:00", None);
    let reminders = EventReminders {
        use_default: false,
        overrides: Vec::new(),
    };
    occurrence.reminders = Some(reminders.clone());
    occurrence.visibility = Some(EventVisibility::Private);
    occurrence.transparency = Some(EventTransparency::Transparent);

    occurrence.apply_to(&mut event);

    assert_eq!(event.reminders, reminders);
    assert_eq!(event.visibility, EventVisibility::Private);
    assert_eq!(event.transparency, EventTransparency::Transparent);
    assert_eq!(event.time, occurrence.time);
}

/// The provider echo of an occurrence-scoped edit is the series, whose
/// master keeps the old content; the caller edited one instance, so the
/// response must read as that instance while the series is what persists.
#[tokio::test]
async fn occurrence_scoped_update_answers_with_the_occurrence_not_the_series() {
    let recurrence_id = "2026-08-18T20:00:00+00:00";
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.echo_overrides = vec![
        echo_override("2026-08-17T20:00:00+00:00", None),
        echo_override(recurrence_id, None),
    ];
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();

    let event = service(repo, provider, FakeTokens::ok())
        .update_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarEventPatch {
                description: Some("Only this occurrence changed".to_string()),
                ..CalendarEventPatch::default()
            },
            CalendarUpdateScope::ThisEvent {
                recurrence_id: recurrence_id.to_string(),
            },
        )
        .await
        .unwrap();

    let expected = echo_override(recurrence_id, None);
    assert_eq!(event.title, "Renamed occurrence");
    assert_eq!(
        event.description.as_deref(),
        Some("Only this occurrence changed")
    );
    assert_eq!(event.status, EventStatus::Tentative);
    assert_eq!(event.time, expected.time);
    let persisted = upserts.lock().unwrap();
    assert_eq!(
        persisted[0].event.title, "Echo",
        "the series master is stored untouched; only the response reads as the occurrence"
    );
    assert_eq!(persisted[0].overrides.len(), 2);
}

/// An occurrence-scoped RSVP is recorded on the exception, so the response
/// must carry that occurrence's attendee list rather than the series answer.
#[tokio::test]
async fn occurrence_scoped_rsvp_answers_with_the_occurrence_attendees() {
    let recurrence_id = "2026-08-18T20:00:00+00:00";
    let mut series_self = echo_attendee("self@example.com", true);
    series_self.response_status = AttendeeResponseStatus::Accepted;
    let mut occurrence_self = series_self.clone();
    occurrence_self.response_status = AttendeeResponseStatus::Declined;
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.echo_attendees = vec![series_self];
    provider.echo_overrides = vec![echo_override(recurrence_id, Some(vec![occurrence_self]))];

    let event = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Declined,
        CalendarRsvpScope::ThisEvent {
            recurrence_id: recurrence_id.to_string(),
        },
        None,
    )
    .await
    .unwrap();

    let own = event
        .attendees
        .iter()
        .find(|attendee| attendee.is_self)
        .expect("the requester stays on the occurrence's attendee list");
    assert_eq!(own.response_status, AttendeeResponseStatus::Declined);
}

#[tokio::test]
async fn update_on_a_provider_deleted_event_retires_the_stale_source() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let removed = repo.removed_sources.clone();
    let result = service(
        repo,
        FakeProvider::new(FakeProviderBehavior::Gone),
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            title: Some("Renamed".to_string()),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::All,
    )
    .await;

    assert!(matches!(result, Err(CalendarMutationError::NotFound)));
    let removed = removed.lock().unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].2, "master-id");
}

#[tokio::test]
async fn occurrence_scoped_update_patches_the_instance_not_the_master() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();

    service(repo, provider, FakeTokens::ok())
        .update_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarEventPatch {
                time: Some(timed_time()),
                ..CalendarEventPatch::default()
            },
            CalendarUpdateScope::ThisEvent {
                recurrence_id: "2026-08-18T20:00:00+00:00".to_string(),
            },
        )
        .await
        .unwrap();

    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["instance-update:master-id:2026-08-18T20:00:00+00:00"],
        "an occurrence-scoped update must never patch the series master"
    );
    assert_eq!(upserts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn occurrence_scoped_update_rejects_recurrence_changes() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let result = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            recurrence_lines: Some(vec!["RRULE:FREQ=WEEKLY".to_string()]),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::ThisEvent {
            recurrence_id: "2026-08-18T20:00:00+00:00".to_string(),
        },
    )
    .await;

    assert!(matches!(
        result,
        Err(CalendarMutationError::InvalidInput(_))
    ));
    assert!(calls.lock().unwrap().is_empty());
}

/// The listed occurrence may be a phantom from a stale projection. Nothing
/// must be written, the caller must hear the target is gone, and the fresh
/// series echo must be persisted so the phantom disappears from listings.
#[tokio::test]
async fn occurrence_scoped_update_on_a_vanished_occurrence_persists_the_refresh_and_errors() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let result = service(
        repo,
        FakeProvider::new(FakeProviderBehavior::OccurrenceGone),
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            time: Some(timed_time()),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::ThisEvent {
            recurrence_id: "2026-08-18T20:00:00+00:00".to_string(),
        },
    )
    .await;

    assert!(matches!(
        result,
        Err(CalendarMutationError::OccurrenceNotFound)
    ));
    assert_eq!(
        upserts.lock().unwrap().len(),
        1,
        "the provider's fresh view of the series converges the stale projection"
    );
    assert!(removed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn occurrence_scoped_update_on_a_vanished_series_retires_the_source() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let result = service(
        repo,
        FakeProvider::new(FakeProviderBehavior::Gone),
        FakeTokens::ok(),
    )
    .update_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarEventPatch {
            title: Some("Renamed".to_string()),
            ..CalendarEventPatch::default()
        },
        CalendarUpdateScope::ThisEvent {
            recurrence_id: "2026-08-18T20:00:00+00:00".to_string(),
        },
    )
    .await;

    assert!(matches!(result, Err(CalendarMutationError::NotFound)));
    assert!(upserts.lock().unwrap().is_empty());
    assert_eq!(removed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn delete_pushes_to_the_provider_then_retires_the_local_source() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let removed = repo.removed_sources.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();

    service(repo, provider, FakeTokens::ok())
        .delete_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarDeletionScope::All,
        )
        .await
        .unwrap();

    assert_eq!(calls.lock().unwrap().as_slice(), ["delete:master-id"]);
    assert_eq!(removed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn rsvp_surfaces_attendance_and_persists_the_echo() {
    let not_attendee = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::NotAttendee),
        FakeTokens::ok(),
    );
    assert!(matches!(
        not_attendee
            .respond_to_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                AttendeeResponseStatus::Accepted,
                CalendarRsvpScope::All,
                None,
            )
            .await,
        Err(CalendarMutationError::NotAttendee)
    ));

    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    service(repo, provider, FakeTokens::ok())
        .respond_to_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            AttendeeResponseStatus::Declined,
            CalendarRsvpScope::ThisEvent {
                recurrence_id: "2026-08-14T22:00:00+00:00".to_string(),
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(upserts.lock().unwrap().len(), 1);
    // The scope reaches the provider intact: an occurrence-scoped response
    // must not silently widen to the series.
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["rsvp:master-id:this:2026-08-14T22:00:00+00:00"]
    );
}

#[tokio::test]
async fn rsvp_addresses_the_requester_inbox_not_the_source_calendar() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let emails = provider.rsvp_self_emails.clone();
    let mut target = mutation_target(false);
    target.actor = ActorInboxes::from_owned(vec![owned(Uuid::now_v7(), "jackson@example.com")]);
    service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap();

    assert_eq!(
        emails.lock().unwrap().as_slice(),
        [vec!["jackson@example.com".to_string()]]
    );
}

#[tokio::test]
async fn rsvp_without_an_address_answers_as_the_copys_inbox() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let emails = provider.rsvp_self_emails.clone();
    let mut target = mutation_target(false);
    // Another connected inbox of the requester is also on the event.
    target.actor = ActorInboxes::from_owned(vec![
        owned(Uuid::now_v7(), "another@example.com"),
        owned(SELF_LINK, "self@example.com"),
    ]);
    service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap();

    assert_eq!(
        emails.lock().unwrap().as_slice(),
        [vec!["self@example.com".to_string()]]
    );
}

#[tokio::test]
async fn rsvp_through_a_delegated_inbox_never_hands_the_subject_email_to_the_provider() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let emails = provider.rsvp_self_emails.clone();
    let mut target = mutation_target(false);
    target.token_identity = CalendarLinkTokenIdentity {
        binding: None,
        fusionauth_user_id: "fusion-jacob".to_string(),
        email_address: "jacob@example.com".to_string(),
        provider: super::super::models::CalendarProvider::Google,
    };
    target.actor = ActorInboxes::from_owned(vec![owned(Uuid::now_v7(), "jackson@example.com")]);
    service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap();

    let recorded = emails.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    assert!(
        recorded[0]
            .iter()
            .any(|email| email == "jackson@example.com")
    );
    assert!(!recorded[0].iter().any(|email| email == "jacob@example.com"));
}

#[tokio::test]
async fn rsvp_through_a_delegated_inbox_without_an_own_inbox_is_not_attendee_before_any_provider_call()
 {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let mut target = mutation_target(false);
    target.actor = None;
    let error = service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap_err();

    assert!(matches!(error, CalendarMutationError::NotAttendee));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn rsvp_echo_marks_actor_inboxes_as_self() {
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.echo_attendees = vec![
        echo_attendee("jacob@example.com", true),
        echo_attendee("self@example.com", false),
    ];
    let event = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap();

    assert!(!event.attendees[0].is_self);
    assert!(event.attendees[1].is_self);
}

#[tokio::test]
async fn token_and_provider_failures_map_to_typed_errors() {
    let reauth = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::reauth(),
    );
    assert!(matches!(
        reauth
            .delete_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                CalendarDeletionScope::All
            )
            .await,
        Err(CalendarMutationError::ReauthRequired(_))
    ));

    let transient = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Fail(
            CalendarProviderErrorKind::Transient,
        )),
        FakeTokens::ok(),
    );
    assert!(matches!(
        transient
            .delete_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                CalendarDeletionScope::All
            )
            .await,
        Err(CalendarMutationError::Retryable(_))
    ));

    let permanent = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Fail(
            CalendarProviderErrorKind::Permanent,
        )),
        FakeTokens::ok(),
    );
    assert!(matches!(
        permanent
            .delete_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                CalendarDeletionScope::All
            )
            .await,
        Err(CalendarMutationError::ProviderRejected(_))
    ));
}

#[test]
fn empty_patch_is_detected() {
    assert!(CalendarEventPatch::default().is_empty());
    assert!(
        !CalendarEventPatch {
            title: Some("t".to_string()),
            ..CalendarEventPatch::default()
        }
        .is_empty()
    );
}

/// Attaching or detaching a conference is a complete edit on its own, so a
/// patch carrying only a conference change must not be rejected as empty.
#[test]
fn a_conference_only_patch_is_not_empty() {
    for change in [ConferenceChange::GoogleMeet, ConferenceChange::Removed] {
        assert!(
            !CalendarEventPatch {
                conference: Some(change),
                ..CalendarEventPatch::default()
            }
            .is_empty()
        );
    }
}

#[tokio::test]
async fn scoped_deletions_reshape_or_retire_the_series() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let svc = service(repo, provider, FakeTokens::ok());

    svc.delete_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarDeletionScope::ThisEvent {
            recurrence_id: "2026-08-10T09:00:00+00:00".to_string(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        ["instance:master-id:2026-08-10T09:00:00+00:00"],
        "single-occurrence deletions address the recurring master"
    );
    assert_eq!(
        upserts.lock().unwrap().len(),
        1,
        "the surviving series echo is persisted"
    );
    assert!(removed.lock().unwrap().is_empty());

    svc.delete_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarDeletionScope::ThisAndFollowing {
            recurrence_id: "2026-08-12T09:00:00+00:00".to_string(),
        },
    )
    .await
    .unwrap();
    assert_eq!(upserts.lock().unwrap().len(), 2);
    assert!(
        removed.lock().unwrap().is_empty(),
        "a series that keeps its id keeps its source"
    );
}

/// Google answers a change to the recurrence of a series split off another
/// with a new event under a new id and UID, so the echo lands on a new entity.
/// The old id's source goes with it, or its entity stays on the calendar,
/// future occurrences included, until the tombstone syncs.
#[tokio::test]
async fn truncation_google_answers_with_a_new_series_retires_the_old_source() {
    let target = mutation_target(false);
    let (account_id, calendar_id) = (target.account_id, target.calendar_id);
    let event_id = target.event_id;
    let repo = FakeRepo {
        mutation_target: Some(target),
        retired_events: vec![RetiredCalendarEvent {
            event_id,
            owner_id: "macro|self@example.com".to_string(),
            deleted: true,
            team_ooo_changed: false,
        }],
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.series_replaced_by = Some("replacement-id");
    let broker = RecordingEventBroker::default();
    let svc = service_with_broker(repo, provider, FakeTokens::ok(), broker.clone());

    svc.delete_event(
        "macro|user",
        event_id,
        None,
        CalendarDeletionScope::ThisAndFollowing {
            recurrence_id: "2026-08-12T09:00:00+00:00".to_string(),
        },
    )
    .await
    .unwrap();

    assert_eq!(
        upserts.lock().unwrap()[0]
            .source
            .details()
            .provider_event_id,
        "replacement-id",
        "what is left of the series is stored under Google's new id"
    );
    assert_eq!(
        removed.lock().unwrap().as_slice(),
        [(account_id, calendar_id, "master-id".to_string())],
        "the id that no longer exists loses its source"
    );
    assert!(
        broker
            .published()
            .iter()
            .any(|event| event.key == event_id.to_string()
                && event.payload.get("calendar_event.deleted").is_some()),
        "the old entity's retirement is announced"
    );
}

#[tokio::test]
async fn updating_all_occurrences_of_a_split_series_retires_its_replaced_entity() {
    let target = mutation_target(false);
    let event_id = target.event_id;
    let account_id = target.account_id;
    let calendar_id = target.calendar_id;
    let repo = FakeRepo {
        mutation_target: Some(target),
        retired_events: vec![RetiredCalendarEvent {
            event_id,
            owner_id: "macro|self@example.com".to_string(),
            deleted: true,
            team_ooo_changed: false,
        }],
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.series_replaced_by = Some("replacement-id");
    let broker = RecordingEventBroker::default();
    let svc = service_with_broker(repo, provider, FakeTokens::ok(), broker.clone());

    let patch = CalendarEventPatch {
        recurrence_lines: Some(vec!["RRULE:FREQ=DAILY;COUNT=5".to_string()]),
        ..CalendarEventPatch::default()
    };
    svc.update_event(
        "macro|user",
        event_id,
        None,
        patch,
        CalendarUpdateScope::All,
    )
    .await
    .unwrap();

    assert_eq!(
        upserts.lock().unwrap()[0]
            .source
            .details()
            .provider_event_id,
        "replacement-id",
        "the updated series is stored under Google's replacement id"
    );
    assert_eq!(
        removed.lock().unwrap().as_slice(),
        [(account_id, calendar_id, "master-id".to_string())],
        "the replaced split-series source is retired"
    );
    assert!(
        broker
            .published()
            .iter()
            .any(|event| event.key == event_id.to_string()
                && event.payload.get("calendar_event.deleted").is_some()),
        "the old split-series entity announces calendar_event.deleted so search drops it"
    );
}

/// The series changed at the provider, so the caller hears that the stale row
/// is still there, as for any other write that reached the provider.
#[tokio::test]
async fn a_replaced_series_whose_old_source_stays_reports_the_failure() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        fail_remove_source: true,
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.series_replaced_by = Some("replacement-id");

    let result = service(repo, provider, FakeTokens::ok())
        .delete_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            CalendarDeletionScope::ThisAndFollowing {
                recurrence_id: "2026-08-12T09:00:00+00:00".to_string(),
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(CalendarMutationError::PersistFailed(_))
    ));
    assert_eq!(
        upserts.lock().unwrap().len(),
        1,
        "what is left of the series is stored first"
    );
}

#[tokio::test]
async fn truncation_that_empties_the_series_retires_the_local_source() {
    let repo = FakeRepo {
        mutation_target: Some(mutation_target(false)),
        ..FakeRepo::default()
    };
    let upserts = repo.upserts.clone();
    let removed = repo.removed_sources.clone();
    let svc = service(
        repo,
        FakeProvider::new(FakeProviderBehavior::Gone),
        FakeTokens::ok(),
    );

    svc.delete_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        CalendarDeletionScope::ThisAndFollowing {
            recurrence_id: "2026-08-04T09:00:00+00:00".to_string(),
        },
    )
    .await
    .unwrap();

    assert!(upserts.lock().unwrap().is_empty());
    assert_eq!(removed.lock().unwrap().len(), 1);
}

/// A third-party conference is replaced or detached like any other once the
/// request is explicit: the caller asked, and deleting the event outright —
/// which Macro already allows — destroys strictly more. What protects such a
/// conference is that omitting the field leaves it untouched, covered below.
#[tokio::test]
async fn conference_changes_reach_the_provider_for_any_conference() {
    for change in [ConferenceChange::GoogleMeet, ConferenceChange::Removed] {
        let repo = FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        };
        let provider = FakeProvider::new(FakeProviderBehavior::Echo);
        let calls = provider.calls.clone();
        let result = service(repo, provider, FakeTokens::ok())
            .update_event(
                "macro|user",
                Uuid::now_v7(),
                None,
                CalendarEventPatch {
                    conference: Some(change),
                    ..CalendarEventPatch::default()
                },
                CalendarUpdateScope::All,
            )
            .await;

        assert!(result.is_ok(), "{change:?} failed: {result:?}");
        assert_eq!(calls.lock().unwrap().as_slice(), ["update:master-id"]);
    }
}

fn disconnected(channels: &[(&str, &str)]) -> DisconnectedCalendar {
    DisconnectedCalendar {
        token_identity: token_identity(),
        watch_channels: channels
            .iter()
            .map(|(channel_id, resource_id)| CalendarWatchRelease {
                channel_id: (*channel_id).to_string(),
                resource_id: (*resource_id).to_string(),
            })
            .collect(),
    }
}

#[tokio::test]
async fn disconnecting_calendar_closes_every_open_watch_channel() {
    let link_id = Uuid::now_v7();
    let repo = FakeRepo {
        disconnected: Some(disconnected(&[
            ("channel-a", "resource-a"),
            ("channel-b", "resource-b"),
        ])),
        ..FakeRepo::default()
    };
    let requests = repo.disconnect_requests.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();

    service(repo, provider, FakeTokens::ok())
        .disconnect_calendar("macro|user", link_id)
        .await
        .unwrap();

    assert_eq!(
        requests.lock().unwrap().as_slice(),
        [("macro|user".to_string(), link_id)]
    );
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        [
            "stop:channel-a:resource-a".to_string(),
            "stop:channel-b:resource-b".to_string()
        ]
    );
}

#[tokio::test]
async fn disconnecting_calendar_nudges_the_links_calendar_viewers() {
    let link_id = Uuid::now_v7();
    let repo = FakeRepo {
        disconnected: Some(disconnected(&[])),
        ..FakeRepo::default()
    };
    let refresh = RecordingRefreshNotifier::default();
    service_with_refresh(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        refresh.clone(),
    )
    .disconnect_calendar("macro|user", link_id)
    .await
    .unwrap();

    assert_eq!(
        refresh.notified.lock().expect("notifier lock").as_slice(),
        [("macro|user".to_string(), link_id, true)]
    );
}

#[tokio::test]
async fn disconnecting_calendar_publishes_calendar_link_disconnected() {
    let link_id = Uuid::now_v7();
    let repo = FakeRepo {
        disconnected: Some(disconnected(&[])),
        ..FakeRepo::default()
    };
    let broker = RecordingEventBroker::default();
    service_with_broker(
        repo,
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
        broker.clone(),
    )
    .disconnect_calendar("macro|user", link_id)
    .await
    .unwrap();

    let published = broker.published();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].key, link_id.to_string());
    assert_eq!(
        published[0].payload["calendar.link_disconnected"],
        serde_json::json!({
            "email_link_id": link_id.to_string(),
        })
    );
}

/// The local removal has already committed by the time channels are closed, so
/// a provider or token failure must not report the disconnect as failed — the
/// stale channel resolves to no watch target and expires on its own.
#[tokio::test]
async fn disconnecting_calendar_survives_a_provider_that_cannot_close_channels() {
    let repo = FakeRepo {
        disconnected: Some(disconnected(&[("channel-a", "resource-a")])),
        ..FakeRepo::default()
    };
    let provider = FakeProvider::new(FakeProviderBehavior::Fail(
        CalendarProviderErrorKind::Transient,
    ));
    assert!(
        service(repo.clone(), provider, FakeTokens::ok())
            .disconnect_calendar("macro|user", Uuid::now_v7())
            .await
            .is_ok()
    );

    let unreachable_token = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = unreachable_token.calls.clone();
    assert!(
        service(repo, unreachable_token, FakeTokens::reauth())
            .disconnect_calendar("macro|user", Uuid::now_v7())
            .await
            .is_ok()
    );
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn disconnecting_an_inbox_the_requester_does_not_own_is_not_found() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    assert!(matches!(
        service(FakeRepo::default(), provider, FakeTokens::ok())
            .disconnect_calendar("macro|other", Uuid::now_v7())
            .await,
        Err(CalendarMutationError::NotFound)
    ));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn keyed_deletion_replays_after_the_canonical_event_has_disappeared() {
    use crate::ports::CalendarCreationRecoveryService;
    let target = creation_target(false);
    let calendar_id = target.calendar_id;
    let key = Uuid::now_v7();
    let expected = crate::models::creation_provider_id(key, &target.owner_id);
    let repo = FakeRepo {
        creation_target: Some(target),
        mutation_target: None,
        ..Default::default()
    };
    let removed = repo.removed_sources.clone();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let svc = service(repo, provider, FakeTokens::ok());
    svc.delete_created_event("macro|user", calendar_id, key)
        .await
        .unwrap();
    svc.delete_created_event("macro|user", calendar_id, key)
        .await
        .unwrap();
    assert_eq!(
        calls.lock().unwrap().as_slice(),
        [format!("delete:{expected}"), format!("delete:{expected}")]
    );
    assert_eq!(removed.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn keyed_deletion_requires_current_writable_calendar_access() {
    use crate::ports::CalendarCreationRecoveryService;
    for target in [None, Some(creation_target(true))] {
        let repo = FakeRepo {
            creation_target: target,
            ..Default::default()
        };
        let provider = FakeProvider::new(FakeProviderBehavior::Echo);
        let calls = provider.calls.clone();
        assert!(
            service(repo, provider, FakeTokens::ok())
                .delete_created_event("macro|user", Uuid::now_v7(), Uuid::now_v7())
                .await
                .is_err()
        );
        assert!(calls.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn rsvp_uses_only_the_selected_owned_address_for_both_scopes() {
    for scope in [
        CalendarRsvpScope::All,
        CalendarRsvpScope::ThisEvent {
            recurrence_id: "2026-08-18T20:00:00+00:00".into(),
        },
    ] {
        let provider = FakeProvider::new(FakeProviderBehavior::Echo);
        let emails = provider.rsvp_self_emails.clone();
        let mut target = mutation_target(false);
        target.actor = ActorInboxes::from_owned(vec![
            owned(SELF_LINK, "first@example.com"),
            owned(Uuid::now_v7(), "chosen@example.com"),
        ]);
        service(
            FakeRepo {
                mutation_target: Some(target),
                ..FakeRepo::default()
            },
            provider,
            FakeTokens::ok(),
        )
        .respond_to_event(
            "macro|user",
            Uuid::now_v7(),
            None,
            AttendeeResponseStatus::Accepted,
            scope,
            Some("CHOSEN@example.com".into()),
        )
        .await
        .unwrap();
        assert_eq!(
            *emails.lock().unwrap(),
            vec![vec!["chosen@example.com".to_string()]]
        );
    }
}

#[tokio::test]
async fn rsvp_rejects_a_selected_address_the_requester_does_not_own() {
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let error = service(
        FakeRepo {
            mutation_target: Some(mutation_target(false)),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|user",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        Some("someone-else@example.com".into()),
    )
    .await
    .unwrap_err();
    assert!(matches!(error, CalendarMutationError::NotAttendee));
    assert!(calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn outlook_write_pause_rejects_provider_operations_before_fetching_tokens() {
    let mut creation = creation_target(false);
    creation.token_identity.provider = super::super::models::CalendarProvider::Outlook;
    let mut mutation = mutation_target(false);
    mutation.token_identity.provider = super::super::models::CalendarProvider::Outlook;
    let event_id = mutation.event_id;
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();
    let svc = service(
        FakeRepo {
            creation_target: Some(creation),
            mutation_target: Some(mutation),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .with_outlook_writes_enabled(false);
    assert!(matches!(
        svc.create_event("macro|self@example.com", None, None, draft())
            .await,
        Err(CalendarMutationError::Retryable(_))
    ));
    assert!(matches!(
        svc.delete_event(
            "macro|self@example.com",
            event_id,
            None,
            CalendarDeletionScope::All
        )
        .await,
        Err(CalendarMutationError::Retryable(_))
    ));
    assert!(matches!(
        svc.respond_to_event(
            "macro|self@example.com",
            event_id,
            None,
            AttendeeResponseStatus::Accepted,
            CalendarRsvpScope::All,
            None
        )
        .await,
        Err(CalendarMutationError::Retryable(_))
    ));
    assert!(calls.lock().unwrap().is_empty());
    let google = service(
        FakeRepo {
            creation_target: Some(creation_target(false)),
            ..FakeRepo::default()
        },
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    )
    .with_outlook_writes_enabled(false);
    google
        .create_event("macro|self@example.com", None, None, draft())
        .await
        .unwrap();
}

mod copies;
mod copy;
mod details;
mod guest_policy;
mod invite;
mod join;
mod organizer_copy;
mod replacement;

#[test]
fn a_refused_change_shows_its_message_without_the_request_prefix() {
    let refused = provider_error(CalendarProviderError::refused("Edit it in Outlook."));
    let failed = provider_error(CalendarProviderError::new(
        CalendarProviderErrorKind::Permanent,
        "Outlook refused the change",
    ));

    assert!(
        matches!(refused, CalendarMutationError::ProviderRejected(m) if m == "Edit it in Outlook.")
    );
    assert!(matches!(
        failed,
        CalendarMutationError::ProviderRejected(m)
            if m == "Calendar provider request failed: Outlook refused the change"
    ));
}

#[tokio::test]
async fn a_changed_calendar_color_nudges_its_inbox_viewers_and_an_unchanged_one_does_not() {
    use crate::calendar_color::{CalendarColor, CalendarColorWrite};

    let link_id = Uuid::now_v7();
    let calendar_id = Uuid::now_v7();
    for (write, expected) in [
        (
            CalendarColorWrite::Changed {
                email_link_id: link_id,
            },
            vec![("macro|user".to_string(), link_id, false)],
        ),
        (CalendarColorWrite::Unchanged, Vec::new()),
    ] {
        let refresh = RecordingRefreshNotifier::default();
        service_with_refresh(
            FakeRepo {
                calendar_color_write: write,
                ..FakeRepo::default()
            },
            FakeProvider::new(FakeProviderBehavior::Echo),
            FakeTokens::ok(),
            refresh.clone(),
        )
        .set_calendar_color(
            "macro|user",
            calendar_id,
            Some(CalendarColor::parse("#5c8aee").unwrap()),
        )
        .await
        .unwrap();

        assert_eq!(
            *refresh.notified.lock().expect("notifier lock"),
            expected,
            "{write:?}"
        );
    }
}

#[tokio::test]
async fn a_calendar_the_requester_cannot_see_is_not_found() {
    let result = service(
        FakeRepo::default(),
        FakeProvider::new(FakeProviderBehavior::Echo),
        FakeTokens::ok(),
    )
    .set_calendar_color("macro|user", Uuid::now_v7(), None)
    .await;

    assert!(matches!(result, Err(CalendarMutationError::NotFound)));
}

#[tokio::test]
async fn rsvp_answers_as_a_linked_inbox_and_marks_the_returned_copy() {
    let linked_link = Uuid::now_v7();
    let mut provider = FakeProvider::new(FakeProviderBehavior::Echo);
    provider.echo_attendees = vec![
        echo_attendee("host@example.com", false),
        echo_attendee("linked@example.com", false),
    ];
    let emails = provider.rsvp_self_emails.clone();

    let mut target = mutation_target(false);
    target.email_link_id = linked_link;
    target.organizer_email = Some("host@example.com".to_string());
    target.token_identity.email_address = "linked@example.com".to_string();
    target.actor = ActorInboxes::from_owned(vec![
        owned(Uuid::now_v7(), "main@example.com"),
        linked(linked_link, "linked@example.com"),
    ]);

    let event = service(
        FakeRepo {
            mutation_target: Some(target.clone()),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|main@example.com",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        Some("linked@example.com".to_string()),
    )
    .await
    .unwrap();

    assert_eq!(
        emails.lock().unwrap().as_slice(),
        [vec!["linked@example.com".to_string()]]
    );
    assert!(event.viewer_can.rsvp);
    assert!(
        event
            .attendees
            .iter()
            .any(|attendee| attendee.email == "linked@example.com" && attendee.is_self)
    );

    // Without responding_email (as from calendar event details), the copy's linked inbox answers.
    let mut provider_without_address = FakeProvider::new(FakeProviderBehavior::Echo);
    provider_without_address.echo_attendees = vec![
        echo_attendee("host@example.com", false),
        echo_attendee("linked@example.com", false),
    ];
    let fallback_emails = provider_without_address.rsvp_self_emails.clone();
    service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider_without_address,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|main@example.com",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        fallback_emails.lock().unwrap().as_slice(),
        [vec!["linked@example.com".to_string()]]
    );
}

#[tokio::test]
async fn rsvp_refuses_an_unlinked_address_before_calling_the_provider() {
    let own_link = Uuid::now_v7();
    let linked_link = Uuid::now_v7();
    let provider = FakeProvider::new(FakeProviderBehavior::Echo);
    let calls = provider.calls.clone();

    let mut target = mutation_target(false);
    target.email_link_id = linked_link;
    target.actor = ActorInboxes::from_owned(vec![
        owned(own_link, "main@example.com"),
        linked(linked_link, "linked@example.com"),
    ]);

    let error = service(
        FakeRepo {
            mutation_target: Some(target),
            ..FakeRepo::default()
        },
        provider,
        FakeTokens::ok(),
    )
    .respond_to_event(
        "macro|main@example.com",
        Uuid::now_v7(),
        None,
        AttendeeResponseStatus::Accepted,
        CalendarRsvpScope::All,
        Some("unlinked@example.com".to_string()),
    )
    .await
    .unwrap_err();
    assert!(matches!(error, CalendarMutationError::NotAttendee));
    assert!(calls.lock().unwrap().is_empty());
}
