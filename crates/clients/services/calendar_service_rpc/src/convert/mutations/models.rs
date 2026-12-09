//! Proto ↔ API model and enum conversions for `CalendarMutations`.

use macro_rpc::convert::{
    ConversionError, date_time, enumeration, required, required_into, timestamp,
};

use crate::api::{
    AttendeeResponseStatus, CalendarAttendee, CalendarAttendeeInput, CalendarCapabilities,
    CalendarEvent, CalendarEventDraft, CalendarEventPatch, CalendarEventSourceContent,
    CalendarJoinRequest, CalendarJoinRequestStatus, CalendarProvider, ConferenceChange,
    ConferenceProvider, EventReminderOverride, EventReminders, EventStatus, EventTime,
    EventTransparency, EventType, EventVisibility, GuestPolicy, OutOfOfficeAutoDeclineMode,
    OutOfOfficeProperties, ViewerCapabilities, VisibleCalendar,
};
use crate::convert::{format_naive_date, naive_date, optional_uuid, uuid};
use crate::generated as proto;

// Value objects and enums

impl From<EventTime> for proto::EventTime {
    fn from(time: EventTime) -> Self {
        use proto::event_time::Kind;
        Self {
            kind: Some(match time {
                EventTime::Timed {
                    starts_at,
                    ends_at,
                    time_zone,
                } => Kind::Timed(proto::TimedEventTime {
                    starts_at: Some(timestamp(starts_at)),
                    ends_at: Some(timestamp(ends_at)),
                    time_zone,
                }),
                EventTime::AllDay {
                    start_date,
                    end_date,
                } => Kind::AllDay(proto::AllDayEventTime {
                    start_date: format_naive_date(start_date),
                    end_date: format_naive_date(end_date),
                }),
            }),
        }
    }
}

impl TryFrom<proto::EventTime> for EventTime {
    type Error = ConversionError;

    fn try_from(time: proto::EventTime) -> Result<Self, ConversionError> {
        use proto::event_time::Kind;
        match required(time.kind, "time")? {
            Kind::Timed(timed) => Ok(Self::Timed {
                starts_at: date_time(timed.starts_at, "starts_at")?,
                ends_at: date_time(timed.ends_at, "ends_at")?,
                time_zone: timed.time_zone,
            }),
            Kind::AllDay(all_day) => Ok(Self::AllDay {
                start_date: naive_date(&all_day.start_date, "start_date")?,
                end_date: naive_date(&all_day.end_date, "end_date")?,
            }),
        }
    }
}

fn proto_event_status(status: EventStatus) -> proto::EventStatus {
    match status {
        EventStatus::Confirmed => proto::EventStatus::Confirmed,
        EventStatus::Tentative => proto::EventStatus::Tentative,
        EventStatus::Cancelled => proto::EventStatus::Cancelled,
    }
}

fn parse_event_status(value: i32, field: &'static str) -> Result<EventStatus, ConversionError> {
    enumeration(value, field, |status| match status {
        proto::EventStatus::Unspecified => None,
        proto::EventStatus::Confirmed => Some(EventStatus::Confirmed),
        proto::EventStatus::Tentative => Some(EventStatus::Tentative),
        proto::EventStatus::Cancelled => Some(EventStatus::Cancelled),
    })
}

fn proto_visibility(visibility: EventVisibility) -> proto::EventVisibility {
    match visibility {
        EventVisibility::Default => proto::EventVisibility::Default,
        EventVisibility::Public => proto::EventVisibility::Public,
        EventVisibility::Private => proto::EventVisibility::Private,
        EventVisibility::Confidential => proto::EventVisibility::Confidential,
    }
}

fn parse_visibility(value: i32, field: &'static str) -> Result<EventVisibility, ConversionError> {
    enumeration(value, field, |visibility| match visibility {
        proto::EventVisibility::Unspecified => None,
        proto::EventVisibility::Default => Some(EventVisibility::Default),
        proto::EventVisibility::Public => Some(EventVisibility::Public),
        proto::EventVisibility::Private => Some(EventVisibility::Private),
        proto::EventVisibility::Confidential => Some(EventVisibility::Confidential),
    })
}

fn proto_transparency(transparency: EventTransparency) -> proto::EventTransparency {
    match transparency {
        EventTransparency::Opaque => proto::EventTransparency::Opaque,
        EventTransparency::Transparent => proto::EventTransparency::Transparent,
    }
}

fn parse_transparency(
    value: i32,
    field: &'static str,
) -> Result<EventTransparency, ConversionError> {
    enumeration(value, field, |transparency| match transparency {
        proto::EventTransparency::Unspecified => None,
        proto::EventTransparency::Opaque => Some(EventTransparency::Opaque),
        proto::EventTransparency::Transparent => Some(EventTransparency::Transparent),
    })
}

fn proto_event_type(event_type: EventType) -> proto::EventType {
    match event_type {
        EventType::Default => proto::EventType::Default,
        EventType::OutOfOffice => proto::EventType::OutOfOffice,
        EventType::FocusTime => proto::EventType::FocusTime,
        EventType::WorkingLocation => proto::EventType::WorkingLocation,
        EventType::Birthday => proto::EventType::Birthday,
        EventType::FromGmail => proto::EventType::FromGmail,
    }
}

fn parse_event_type(value: i32, field: &'static str) -> Result<EventType, ConversionError> {
    enumeration(value, field, |event_type| match event_type {
        proto::EventType::Unspecified => None,
        proto::EventType::Default => Some(EventType::Default),
        proto::EventType::OutOfOffice => Some(EventType::OutOfOffice),
        proto::EventType::FocusTime => Some(EventType::FocusTime),
        proto::EventType::WorkingLocation => Some(EventType::WorkingLocation),
        proto::EventType::Birthday => Some(EventType::Birthday),
        proto::EventType::FromGmail => Some(EventType::FromGmail),
    })
}

fn proto_auto_decline_mode(mode: OutOfOfficeAutoDeclineMode) -> proto::OutOfOfficeAutoDeclineMode {
    match mode {
        OutOfOfficeAutoDeclineMode::DeclineNone => proto::OutOfOfficeAutoDeclineMode::DeclineNone,
        OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations => {
            proto::OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations
        }
        OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations => {
            proto::OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations
        }
    }
}

fn parse_auto_decline_mode(
    value: i32,
    field: &'static str,
) -> Result<OutOfOfficeAutoDeclineMode, ConversionError> {
    enumeration(value, field, |mode| match mode {
        proto::OutOfOfficeAutoDeclineMode::Unspecified => None,
        proto::OutOfOfficeAutoDeclineMode::DeclineNone => {
            Some(OutOfOfficeAutoDeclineMode::DeclineNone)
        }
        proto::OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations => {
            Some(OutOfOfficeAutoDeclineMode::DeclineAllConflictingInvitations)
        }
        proto::OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations => {
            Some(OutOfOfficeAutoDeclineMode::DeclineOnlyNewConflictingInvitations)
        }
    })
}

impl From<OutOfOfficeProperties> for proto::OutOfOfficeProperties {
    fn from(properties: OutOfOfficeProperties) -> Self {
        Self {
            auto_decline_mode: proto_auto_decline_mode(properties.auto_decline_mode).into(),
            decline_message: properties.decline_message,
        }
    }
}

impl TryFrom<proto::OutOfOfficeProperties> for OutOfOfficeProperties {
    type Error = ConversionError;

    fn try_from(properties: proto::OutOfOfficeProperties) -> Result<Self, ConversionError> {
        Ok(Self {
            auto_decline_mode: parse_auto_decline_mode(
                properties.auto_decline_mode,
                "auto_decline_mode",
            )?,
            decline_message: properties.decline_message,
        })
    }
}

fn proto_conference_provider(provider: ConferenceProvider) -> proto::ConferenceProvider {
    match provider {
        ConferenceProvider::MicrosoftTeams => proto::ConferenceProvider::MicrosoftTeams,
        ConferenceProvider::GoogleMeet => proto::ConferenceProvider::GoogleMeet,
        ConferenceProvider::Other => proto::ConferenceProvider::Other,
    }
}

fn parse_conference_provider(
    value: i32,
    field: &'static str,
) -> Result<ConferenceProvider, ConversionError> {
    enumeration(value, field, |provider| match provider {
        proto::ConferenceProvider::Unspecified => None,
        proto::ConferenceProvider::MicrosoftTeams => Some(ConferenceProvider::MicrosoftTeams),
        proto::ConferenceProvider::GoogleMeet => Some(ConferenceProvider::GoogleMeet),
        proto::ConferenceProvider::Other => Some(ConferenceProvider::Other),
    })
}

fn proto_conference_change(change: ConferenceChange) -> proto::ConferenceChange {
    match change {
        ConferenceChange::ProviderDefault => proto::ConferenceChange::ProviderDefault,
        ConferenceChange::MicrosoftTeams => proto::ConferenceChange::MicrosoftTeams,
        ConferenceChange::GoogleMeet => proto::ConferenceChange::GoogleMeet,
        ConferenceChange::Removed => proto::ConferenceChange::Removed,
    }
}

fn parse_conference_change(
    value: i32,
    field: &'static str,
) -> Result<ConferenceChange, ConversionError> {
    enumeration(value, field, |change| match change {
        proto::ConferenceChange::Unspecified => None,
        proto::ConferenceChange::ProviderDefault => Some(ConferenceChange::ProviderDefault),
        proto::ConferenceChange::MicrosoftTeams => Some(ConferenceChange::MicrosoftTeams),
        proto::ConferenceChange::GoogleMeet => Some(ConferenceChange::GoogleMeet),
        proto::ConferenceChange::Removed => Some(ConferenceChange::Removed),
    })
}

pub(super) fn proto_response_status(
    status: AttendeeResponseStatus,
) -> proto::AttendeeResponseStatus {
    match status {
        AttendeeResponseStatus::NeedsAction => proto::AttendeeResponseStatus::NeedsAction,
        AttendeeResponseStatus::Accepted => proto::AttendeeResponseStatus::Accepted,
        AttendeeResponseStatus::Declined => proto::AttendeeResponseStatus::Declined,
        AttendeeResponseStatus::Tentative => proto::AttendeeResponseStatus::Tentative,
    }
}

pub(super) fn parse_response_status(
    value: i32,
    field: &'static str,
) -> Result<AttendeeResponseStatus, ConversionError> {
    enumeration(value, field, |status| match status {
        proto::AttendeeResponseStatus::Unspecified => None,
        proto::AttendeeResponseStatus::NeedsAction => Some(AttendeeResponseStatus::NeedsAction),
        proto::AttendeeResponseStatus::Accepted => Some(AttendeeResponseStatus::Accepted),
        proto::AttendeeResponseStatus::Declined => Some(AttendeeResponseStatus::Declined),
        proto::AttendeeResponseStatus::Tentative => Some(AttendeeResponseStatus::Tentative),
    })
}

fn proto_calendar_provider(provider: CalendarProvider) -> proto::CalendarProvider {
    match provider {
        CalendarProvider::Google => proto::CalendarProvider::Google,
        CalendarProvider::Outlook => proto::CalendarProvider::Outlook,
    }
}

fn parse_calendar_provider(
    value: i32,
    field: &'static str,
) -> Result<CalendarProvider, ConversionError> {
    enumeration(value, field, |provider| match provider {
        proto::CalendarProvider::Unspecified => None,
        proto::CalendarProvider::Google => Some(CalendarProvider::Google),
        proto::CalendarProvider::Outlook => Some(CalendarProvider::Outlook),
    })
}

impl From<EventReminderOverride> for proto::EventReminderOverride {
    fn from(reminder: EventReminderOverride) -> Self {
        Self {
            method: reminder.method,
            minutes: reminder.minutes,
        }
    }
}

impl From<proto::EventReminderOverride> for EventReminderOverride {
    fn from(reminder: proto::EventReminderOverride) -> Self {
        Self {
            method: reminder.method,
            minutes: reminder.minutes,
        }
    }
}

impl From<EventReminders> for proto::EventReminders {
    fn from(reminders: EventReminders) -> Self {
        Self {
            use_default: reminders.use_default,
            overrides: reminders.overrides.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<proto::EventReminders> for EventReminders {
    fn from(reminders: proto::EventReminders) -> Self {
        Self {
            use_default: reminders.use_default,
            overrides: reminders.overrides.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<GuestPolicy> for proto::GuestPolicy {
    fn from(policy: GuestPolicy) -> Self {
        Self {
            can_modify: policy.can_modify,
            can_invite_others: policy.can_invite_others,
            can_see_other_guests: policy.can_see_other_guests,
        }
    }
}

impl From<proto::GuestPolicy> for GuestPolicy {
    fn from(policy: proto::GuestPolicy) -> Self {
        Self {
            can_modify: policy.can_modify,
            can_invite_others: policy.can_invite_others,
            can_see_other_guests: policy.can_see_other_guests,
        }
    }
}

impl From<ViewerCapabilities> for proto::ViewerCapabilities {
    fn from(capabilities: ViewerCapabilities) -> Self {
        Self {
            edit_details: capabilities.edit_details,
            invite_guests: capabilities.invite_guests,
            remove_guests: capabilities.remove_guests,
            set_guest_policy: capabilities.set_guest_policy,
            rsvp: capabilities.rsvp,
            organize: capabilities.organize,
        }
    }
}

impl From<proto::ViewerCapabilities> for ViewerCapabilities {
    fn from(capabilities: proto::ViewerCapabilities) -> Self {
        Self {
            edit_details: capabilities.edit_details,
            invite_guests: capabilities.invite_guests,
            remove_guests: capabilities.remove_guests,
            set_guest_policy: capabilities.set_guest_policy,
            rsvp: capabilities.rsvp,
            organize: capabilities.organize,
        }
    }
}

impl From<CalendarAttendeeInput> for proto::CalendarAttendeeInput {
    fn from(attendee: CalendarAttendeeInput) -> Self {
        Self {
            email: attendee.email,
            is_optional: attendee.is_optional,
            response_status: attendee
                .response_status
                .map(|status| proto_response_status(status).into()),
        }
    }
}

impl TryFrom<proto::CalendarAttendeeInput> for CalendarAttendeeInput {
    type Error = ConversionError;

    fn try_from(attendee: proto::CalendarAttendeeInput) -> Result<Self, ConversionError> {
        Ok(Self {
            email: attendee.email,
            is_optional: attendee.is_optional,
            response_status: attendee
                .response_status
                .map(|status| parse_response_status(status, "response_status"))
                .transpose()?,
        })
    }
}

impl From<CalendarAttendee> for proto::CalendarAttendee {
    fn from(attendee: CalendarAttendee) -> Self {
        Self {
            email: attendee.email,
            display_name: attendee.display_name,
            response_status: proto_response_status(attendee.response_status).into(),
            is_organizer: attendee.is_organizer,
            is_optional: attendee.is_optional,
            is_self: attendee.is_self,
            comment: attendee.comment,
        }
    }
}

impl TryFrom<proto::CalendarAttendee> for CalendarAttendee {
    type Error = ConversionError;

    fn try_from(attendee: proto::CalendarAttendee) -> Result<Self, ConversionError> {
        Ok(Self {
            email: attendee.email,
            display_name: attendee.display_name,
            response_status: parse_response_status(attendee.response_status, "response_status")?,
            is_organizer: attendee.is_organizer,
            is_optional: attendee.is_optional,
            is_self: attendee.is_self,
            comment: attendee.comment,
        })
    }
}

impl From<CalendarEventDraft> for proto::CalendarEventDraft {
    fn from(draft: CalendarEventDraft) -> Self {
        Self {
            idempotency_key: draft.idempotency_key.map(|id| id.to_string()),
            title: draft.title,
            description: draft.description,
            location: draft.location,
            time: Some(draft.time.into()),
            attendees: draft.attendees.into_iter().map(Into::into).collect(),
            recurrence_lines: draft.recurrence_lines,
            visibility: draft.visibility.map(|v| proto_visibility(v).into()),
            transparency: draft.transparency.map(|t| proto_transparency(t).into()),
            reminders: draft.reminders.map(Into::into),
            conference: draft.conference.map(|c| proto_conference_change(c).into()),
            out_of_office: draft.out_of_office.map(Into::into),
            guest_policy: draft.guest_policy.map(Into::into),
        }
    }
}

impl TryFrom<proto::CalendarEventDraft> for CalendarEventDraft {
    type Error = ConversionError;

    fn try_from(draft: proto::CalendarEventDraft) -> Result<Self, ConversionError> {
        Ok(Self {
            idempotency_key: optional_uuid(draft.idempotency_key, "idempotency_key")?,
            title: draft.title,
            description: draft.description,
            location: draft.location,
            time: required_into(draft.time, "time")?,
            attendees: draft
                .attendees
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            recurrence_lines: draft.recurrence_lines,
            visibility: draft
                .visibility
                .map(|v| parse_visibility(v, "visibility"))
                .transpose()?,
            transparency: draft
                .transparency
                .map(|t| parse_transparency(t, "transparency"))
                .transpose()?,
            reminders: draft.reminders.map(Into::into),
            conference: draft
                .conference
                .map(|c| parse_conference_change(c, "conference"))
                .transpose()?,
            out_of_office: draft.out_of_office.map(TryInto::try_into).transpose()?,
            guest_policy: draft.guest_policy.map(Into::into),
        })
    }
}

impl From<CalendarEventPatch> for proto::CalendarEventPatch {
    fn from(patch: CalendarEventPatch) -> Self {
        Self {
            title: patch.title,
            description: patch.description,
            location: patch.location,
            time: patch.time.map(Into::into),
            attendees: patch.attendees.map(|attendees| proto::AttendeePatch {
                attendees: attendees.into_iter().map(Into::into).collect(),
            }),
            recurrence_lines: patch
                .recurrence_lines
                .map(|lines| proto::RecurrenceLinesPatch { lines }),
            visibility: patch.visibility.map(|v| proto_visibility(v).into()),
            transparency: patch.transparency.map(|t| proto_transparency(t).into()),
            reminders: patch.reminders.map(Into::into),
            conference: patch.conference.map(|c| proto_conference_change(c).into()),
            out_of_office: patch.out_of_office.map(Into::into),
            guest_policy: patch.guest_policy.map(Into::into),
        }
    }
}

impl TryFrom<proto::CalendarEventPatch> for CalendarEventPatch {
    type Error = ConversionError;

    fn try_from(patch: proto::CalendarEventPatch) -> Result<Self, ConversionError> {
        Ok(Self {
            title: patch.title,
            description: patch.description,
            location: patch.location,
            time: patch.time.map(TryInto::try_into).transpose()?,
            attendees: patch
                .attendees
                .map(|attendees| {
                    attendees
                        .attendees
                        .into_iter()
                        .map(TryInto::try_into)
                        .collect::<Result<Vec<_>, _>>()
                })
                .transpose()?,
            recurrence_lines: patch.recurrence_lines.map(|lines| lines.lines),
            visibility: patch
                .visibility
                .map(|v| parse_visibility(v, "visibility"))
                .transpose()?,
            transparency: patch
                .transparency
                .map(|t| parse_transparency(t, "transparency"))
                .transpose()?,
            reminders: patch.reminders.map(Into::into),
            conference: patch
                .conference
                .map(|c| parse_conference_change(c, "conference"))
                .transpose()?,
            out_of_office: patch.out_of_office.map(TryInto::try_into).transpose()?,
            guest_policy: patch.guest_policy.map(Into::into),
        })
    }
}

impl From<CalendarEventSourceContent> for proto::CalendarEventSourceContent {
    fn from(source: CalendarEventSourceContent) -> Self {
        Self {
            calendar_id: source.calendar_id.to_string(),
            title: source.title,
            description: source.description,
            location: source.location,
            event_type: proto_event_type(source.event_type).into(),
            visibility: proto_visibility(source.visibility).into(),
            transparency: proto_transparency(source.transparency).into(),
            is_read_only: source.is_read_only,
            reminders: Some(source.reminders.into()),
            creator_email: source.creator_email,
            creator_name: source.creator_name,
        }
    }
}

impl TryFrom<proto::CalendarEventSourceContent> for CalendarEventSourceContent {
    type Error = ConversionError;

    fn try_from(source: proto::CalendarEventSourceContent) -> Result<Self, ConversionError> {
        Ok(Self {
            calendar_id: uuid(&source.calendar_id, "calendar_id")?,
            title: source.title,
            description: source.description,
            location: source.location,
            event_type: parse_event_type(source.event_type, "event_type")?,
            visibility: parse_visibility(source.visibility, "visibility")?,
            transparency: parse_transparency(source.transparency, "transparency")?,
            is_read_only: source.is_read_only,
            reminders: required(source.reminders, "reminders")?.into(),
            creator_email: source.creator_email,
            creator_name: source.creator_name,
        })
    }
}

impl From<CalendarEvent> for proto::CalendarEvent {
    fn from(event: CalendarEvent) -> Self {
        Self {
            id: event.id.to_string(),
            owner_id: event.owner_id,
            ical_uid: event.ical_uid,
            calendar_id: event.calendar_id.map(|id| id.to_string()),
            sources: event.sources.into_iter().map(Into::into).collect(),
            title: event.title,
            description: event.description,
            location: event.location,
            status: proto_event_status(event.status).into(),
            visibility: proto_visibility(event.visibility).into(),
            transparency: proto_transparency(event.transparency).into(),
            event_type: proto_event_type(event.event_type).into(),
            time: Some(event.time.into()),
            recurrence_lines: event.recurrence_lines,
            organizer_email: event.organizer_email,
            organizer_name: event.organizer_name,
            creator_email: event.creator_email,
            creator_name: event.creator_name,
            conference_url: event.conference_url,
            conference_provider: event
                .conference_provider
                .map(|p| proto_conference_provider(p).into()),
            sequence: event.sequence,
            is_read_only: event.is_read_only,
            attendees: event.attendees.into_iter().map(Into::into).collect(),
            reminders: Some(event.reminders.into()),
            guest_policy: Some(event.guest_policy.into()),
            is_snapshot: event.is_snapshot,
            viewer_can: Some(event.viewer_can.into()),
            created_at: Some(timestamp(event.created_at)),
            updated_at: Some(timestamp(event.updated_at)),
        }
    }
}

impl TryFrom<proto::CalendarEvent> for CalendarEvent {
    type Error = ConversionError;

    fn try_from(event: proto::CalendarEvent) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&event.id, "id")?,
            owner_id: event.owner_id,
            ical_uid: event.ical_uid,
            calendar_id: optional_uuid(event.calendar_id, "calendar_id")?,
            sources: event
                .sources
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            title: event.title,
            description: event.description,
            location: event.location,
            status: parse_event_status(event.status, "status")?,
            visibility: parse_visibility(event.visibility, "visibility")?,
            transparency: parse_transparency(event.transparency, "transparency")?,
            event_type: parse_event_type(event.event_type, "event_type")?,
            time: required_into(event.time, "time")?,
            recurrence_lines: event.recurrence_lines,
            organizer_email: event.organizer_email,
            organizer_name: event.organizer_name,
            creator_email: event.creator_email,
            creator_name: event.creator_name,
            conference_url: event.conference_url,
            conference_provider: event
                .conference_provider
                .map(|p| parse_conference_provider(p, "conference_provider"))
                .transpose()?,
            sequence: event.sequence,
            is_read_only: event.is_read_only,
            attendees: event
                .attendees
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            reminders: required(event.reminders, "reminders")?.into(),
            guest_policy: required(event.guest_policy, "guest_policy")?.into(),
            is_snapshot: event.is_snapshot,
            viewer_can: required(event.viewer_can, "viewer_can")?.into(),
            created_at: date_time(event.created_at, "created_at")?,
            updated_at: date_time(event.updated_at, "updated_at")?,
        })
    }
}

impl From<CalendarCapabilities> for proto::CalendarCapabilities {
    fn from(capabilities: CalendarCapabilities) -> Self {
        Self {
            conference_provider: capabilities
                .conference_provider
                .map(|p| proto_conference_provider(p).into()),
            remove_conference: capabilities.remove_conference,
            auto_decline: capabilities.auto_decline,
            email_reminders: capabilities.email_reminders,
            custom_recurrence: capabilities.custom_recurrence,
            reset_rsvp: capabilities.reset_rsvp,
            guest_policy: capabilities.guest_policy,
        }
    }
}

impl TryFrom<proto::CalendarCapabilities> for CalendarCapabilities {
    type Error = ConversionError;

    fn try_from(capabilities: proto::CalendarCapabilities) -> Result<Self, ConversionError> {
        Ok(Self {
            conference_provider: capabilities
                .conference_provider
                .map(|p| parse_conference_provider(p, "conference_provider"))
                .transpose()?,
            remove_conference: capabilities.remove_conference,
            auto_decline: capabilities.auto_decline,
            email_reminders: capabilities.email_reminders,
            custom_recurrence: capabilities.custom_recurrence,
            reset_rsvp: capabilities.reset_rsvp,
            guest_policy: capabilities.guest_policy,
        })
    }
}

impl From<VisibleCalendar> for proto::VisibleCalendar {
    fn from(calendar: VisibleCalendar) -> Self {
        Self {
            provider: proto_calendar_provider(calendar.provider).into(),
            capabilities: Some(calendar.capabilities.into()),
            id: calendar.id.to_string(),
            email_link_id: calendar.email_link_id.to_string(),
            email_address: calendar.email_address,
            name: calendar.name,
            color: calendar.color,
            custom_color: calendar.custom_color,
            is_primary: calendar.is_primary,
            is_writable: calendar.is_writable,
            is_subscription: calendar.is_subscription,
            contributes_to_availability: calendar.contributes_to_availability,
            sync_error: calendar.sync_error,
            default_reminders: calendar
                .default_reminders
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::VisibleCalendar> for VisibleCalendar {
    type Error = ConversionError;

    fn try_from(calendar: proto::VisibleCalendar) -> Result<Self, ConversionError> {
        Ok(Self {
            provider: parse_calendar_provider(calendar.provider, "provider")?,
            capabilities: required_into(calendar.capabilities, "capabilities")?,
            id: uuid(&calendar.id, "id")?,
            email_link_id: uuid(&calendar.email_link_id, "email_link_id")?,
            email_address: calendar.email_address,
            name: calendar.name,
            color: calendar.color,
            custom_color: calendar.custom_color,
            is_primary: calendar.is_primary,
            is_writable: calendar.is_writable,
            is_subscription: calendar.is_subscription,
            contributes_to_availability: calendar.contributes_to_availability,
            sync_error: calendar.sync_error,
            default_reminders: calendar
                .default_reminders
                .into_iter()
                .map(Into::into)
                .collect(),
        })
    }
}

fn proto_join_request_status(
    status: CalendarJoinRequestStatus,
) -> proto::CalendarJoinRequestStatus {
    match status {
        CalendarJoinRequestStatus::Pending => proto::CalendarJoinRequestStatus::Pending,
        CalendarJoinRequestStatus::Accepted => proto::CalendarJoinRequestStatus::Accepted,
        CalendarJoinRequestStatus::Declined => proto::CalendarJoinRequestStatus::Declined,
    }
}

fn parse_join_request_status(
    value: i32,
    field: &'static str,
) -> Result<CalendarJoinRequestStatus, ConversionError> {
    enumeration(value, field, |status| match status {
        proto::CalendarJoinRequestStatus::Unspecified => None,
        proto::CalendarJoinRequestStatus::Pending => Some(CalendarJoinRequestStatus::Pending),
        proto::CalendarJoinRequestStatus::Accepted => Some(CalendarJoinRequestStatus::Accepted),
        proto::CalendarJoinRequestStatus::Declined => Some(CalendarJoinRequestStatus::Declined),
    })
}

impl From<CalendarJoinRequest> for proto::CalendarJoinRequest {
    fn from(request: CalendarJoinRequest) -> Self {
        Self {
            id: request.id.to_string(),
            event_id: request.event_id.to_string(),
            requester_id: request.requester_id,
            requester_email: request.requester_email,
            status: proto_join_request_status(request.status).into(),
            created_at: Some(timestamp(request.created_at)),
        }
    }
}

impl TryFrom<proto::CalendarJoinRequest> for CalendarJoinRequest {
    type Error = ConversionError;

    fn try_from(request: proto::CalendarJoinRequest) -> Result<Self, ConversionError> {
        Ok(Self {
            id: uuid(&request.id, "id")?,
            event_id: uuid(&request.event_id, "event_id")?,
            requester_id: request.requester_id,
            requester_email: request.requester_email,
            status: parse_join_request_status(request.status, "status")?,
            created_at: date_time(request.created_at, "created_at")?,
        })
    }
}
