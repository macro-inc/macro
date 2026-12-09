//! Proto ↔ API request and scope conversions for `CalendarMutations`.

mod models;

use macro_rpc::convert::{ConversionError, invalid, required, required_into};
use uuid::Uuid;

use crate::api::{
    CalendarColor, CalendarDeletionScope, CalendarRsvpScope, CalendarUpdateScope,
    CreateEventParams, DeleteEventParams, InviteGuestsParams, MacroUserIdStr, RespondToEventParams,
    UpdateEventParams,
};
use crate::convert::{macro_user_id, non_empty, optional_uuid, uuid};
use crate::generated as proto;
use models::{parse_response_status, proto_response_status};

// Request builders (API → proto)

pub(crate) fn create_event_request(
    acting_user: &MacroUserIdStr<'_>,
    params: CreateEventParams,
) -> proto::CreateEventRequest {
    proto::CreateEventRequest {
        acting_user: acting_user.as_ref().to_owned(),
        email_link_id: params.email_link_id.map(|id| id.to_string()),
        calendar_id: params.calendar_id.map(|id| id.to_string()),
        draft: Some(params.draft.into()),
        macro_call: params.macro_call,
    }
}

pub(crate) fn parse_create_event_request(
    request: proto::CreateEventRequest,
) -> Result<(MacroUserIdStr<'static>, CreateEventParams), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let email_link_id = optional_uuid(request.email_link_id, "email_link_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    let draft = required_into(request.draft, "draft")?;
    Ok((
        acting_user,
        CreateEventParams {
            email_link_id,
            calendar_id,
            draft,
            macro_call: request.macro_call,
        },
    ))
}

pub(crate) fn list_visible_calendars_request(
    acting_user: &MacroUserIdStr<'_>,
) -> proto::ListVisibleCalendarsRequest {
    proto::ListVisibleCalendarsRequest {
        acting_user: acting_user.as_ref().to_owned(),
    }
}

pub(crate) fn parse_list_visible_calendars_request(
    request: proto::ListVisibleCalendarsRequest,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    macro_user_id(request.acting_user, "acting_user")
}

pub(crate) fn set_calendar_color_request(
    acting_user: &MacroUserIdStr<'_>,
    calendar_id: Uuid,
    color: Option<CalendarColor>,
) -> proto::SetCalendarColorRequest {
    proto::SetCalendarColorRequest {
        acting_user: acting_user.as_ref().to_owned(),
        calendar_id: calendar_id.to_string(),
        color: color.map(|c| c.as_str().to_owned()),
    }
}

pub(crate) fn parse_set_calendar_color_request(
    request: proto::SetCalendarColorRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid, Option<CalendarColor>), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let calendar_id = uuid(&request.calendar_id, "calendar_id")?;
    let color = request
        .color
        .as_deref()
        .map(|value| {
            CalendarColor::parse(value).map_err(|_| invalid("color", "must be a #rrggbb hex color"))
        })
        .transpose()?;
    Ok((acting_user, calendar_id, color))
}

pub(crate) fn update_event_request(
    acting_user: &MacroUserIdStr<'_>,
    params: UpdateEventParams,
) -> proto::UpdateEventRequest {
    proto::UpdateEventRequest {
        acting_user: acting_user.as_ref().to_owned(),
        event_id: params.event_id.to_string(),
        calendar_id: params.calendar_id.map(|id| id.to_string()),
        patch: Some(params.patch.into()),
        scope: Some(params.scope.into()),
        macro_call: params.macro_call,
    }
}

pub(crate) fn parse_update_event_request(
    request: proto::UpdateEventRequest,
) -> Result<(MacroUserIdStr<'static>, UpdateEventParams), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let event_id = uuid(&request.event_id, "event_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    let patch = required_into(request.patch, "patch")?;
    let scope = required_into(request.scope, "scope")?;
    Ok((
        acting_user,
        UpdateEventParams {
            event_id,
            calendar_id,
            patch,
            scope,
            macro_call: request.macro_call,
        },
    ))
}

pub(crate) fn delete_event_request(
    acting_user: &MacroUserIdStr<'_>,
    params: DeleteEventParams,
) -> proto::DeleteEventRequest {
    proto::DeleteEventRequest {
        acting_user: acting_user.as_ref().to_owned(),
        event_id: params.event_id.to_string(),
        calendar_id: params.calendar_id.map(|id| id.to_string()),
        scope: Some(params.scope.into()),
    }
}

pub(crate) fn parse_delete_event_request(
    request: proto::DeleteEventRequest,
) -> Result<(MacroUserIdStr<'static>, DeleteEventParams), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let event_id = uuid(&request.event_id, "event_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    let scope = required_into(request.scope, "scope")?;
    Ok((
        acting_user,
        DeleteEventParams {
            event_id,
            calendar_id,
            scope,
        },
    ))
}

pub(crate) fn respond_to_event_request(
    acting_user: &MacroUserIdStr<'_>,
    params: RespondToEventParams,
) -> proto::RespondToEventRequest {
    proto::RespondToEventRequest {
        acting_user: acting_user.as_ref().to_owned(),
        event_id: params.event_id.to_string(),
        calendar_id: params.calendar_id.map(|id| id.to_string()),
        response: proto_response_status(params.response).into(),
        scope: Some(params.scope.into()),
        responding_email: params.responding_email,
    }
}

pub(crate) fn parse_respond_to_event_request(
    request: proto::RespondToEventRequest,
) -> Result<(MacroUserIdStr<'static>, RespondToEventParams), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let event_id = uuid(&request.event_id, "event_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    let response = parse_response_status(request.response, "response")?;
    let scope = required_into(request.scope, "scope")?;
    Ok((
        acting_user,
        RespondToEventParams {
            event_id,
            calendar_id,
            response,
            scope,
            responding_email: request.responding_email,
        },
    ))
}

pub(crate) fn invite_guests_request(
    acting_user: &MacroUserIdStr<'_>,
    params: InviteGuestsParams,
) -> proto::InviteGuestsRequest {
    proto::InviteGuestsRequest {
        acting_user: acting_user.as_ref().to_owned(),
        event_id: params.event_id.to_string(),
        calendar_id: params.calendar_id.map(|id| id.to_string()),
        guests: params.guests.into_iter().map(Into::into).collect(),
        scope: Some(params.scope.into()),
    }
}

pub(crate) fn parse_invite_guests_request(
    request: proto::InviteGuestsRequest,
) -> Result<(MacroUserIdStr<'static>, InviteGuestsParams), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let event_id = uuid(&request.event_id, "event_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    let guests = request
        .guests
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<Vec<_>, _>>()?;
    let scope = required_into(request.scope, "scope")?;
    Ok((
        acting_user,
        InviteGuestsParams {
            event_id,
            calendar_id,
            guests,
            scope,
        },
    ))
}

pub(crate) fn copy_shared_event_request(
    acting_user: &MacroUserIdStr<'_>,
    event_id: Uuid,
    calendar_id: Option<Uuid>,
) -> proto::CopySharedEventRequest {
    proto::CopySharedEventRequest {
        acting_user: acting_user.as_ref().to_owned(),
        event_id: event_id.to_string(),
        calendar_id: calendar_id.map(|id| id.to_string()),
    }
}

pub(crate) fn parse_copy_shared_event_request(
    request: proto::CopySharedEventRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid, Option<Uuid>), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let event_id = uuid(&request.event_id, "event_id")?;
    let calendar_id = optional_uuid(request.calendar_id, "calendar_id")?;
    Ok((acting_user, event_id, calendar_id))
}

pub(crate) fn respond_to_join_request_request(
    acting_user: &MacroUserIdStr<'_>,
    request_id: Uuid,
    accept: bool,
) -> proto::RespondToJoinRequestRequest {
    proto::RespondToJoinRequestRequest {
        acting_user: acting_user.as_ref().to_owned(),
        request_id: request_id.to_string(),
        accept,
    }
}

pub(crate) fn parse_respond_to_join_request_request(
    request: proto::RespondToJoinRequestRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid, bool), ConversionError> {
    let acting_user = macro_user_id(request.acting_user, "acting_user")?;
    let request_id = uuid(&request.request_id, "request_id")?;
    Ok((acting_user, request_id, request.accept))
}

// Scopes

impl From<CalendarUpdateScope> for proto::CalendarUpdateScope {
    fn from(scope: CalendarUpdateScope) -> Self {
        use proto::calendar_update_scope::Scope;
        Self {
            scope: Some(match scope {
                CalendarUpdateScope::All => Scope::All(proto::AllScope {}),
                CalendarUpdateScope::ThisEvent { recurrence_id } => {
                    Scope::ThisEvent(proto::ThisEventScope { recurrence_id })
                }
            }),
        }
    }
}

impl TryFrom<proto::CalendarUpdateScope> for CalendarUpdateScope {
    type Error = ConversionError;

    fn try_from(scope: proto::CalendarUpdateScope) -> Result<Self, ConversionError> {
        use proto::calendar_update_scope::Scope;
        match required(scope.scope, "scope")? {
            Scope::All(_) => Ok(Self::All),
            Scope::ThisEvent(this) => Ok(Self::ThisEvent {
                recurrence_id: non_empty(this.recurrence_id, "recurrence_id")?,
            }),
        }
    }
}

impl From<CalendarDeletionScope> for proto::CalendarDeletionScope {
    fn from(scope: CalendarDeletionScope) -> Self {
        use proto::calendar_deletion_scope::Scope;
        Self {
            scope: Some(match scope {
                CalendarDeletionScope::All => Scope::All(proto::AllScope {}),
                CalendarDeletionScope::ThisEvent { recurrence_id } => {
                    Scope::ThisEvent(proto::ThisEventScope { recurrence_id })
                }
                CalendarDeletionScope::ThisAndFollowing { recurrence_id } => {
                    Scope::ThisAndFollowing(proto::ThisAndFollowingScope { recurrence_id })
                }
            }),
        }
    }
}

impl TryFrom<proto::CalendarDeletionScope> for CalendarDeletionScope {
    type Error = ConversionError;

    fn try_from(scope: proto::CalendarDeletionScope) -> Result<Self, ConversionError> {
        use proto::calendar_deletion_scope::Scope;
        match required(scope.scope, "scope")? {
            Scope::All(_) => Ok(Self::All),
            Scope::ThisEvent(this) => Ok(Self::ThisEvent {
                recurrence_id: non_empty(this.recurrence_id, "recurrence_id")?,
            }),
            Scope::ThisAndFollowing(following) => Ok(Self::ThisAndFollowing {
                recurrence_id: non_empty(following.recurrence_id, "recurrence_id")?,
            }),
        }
    }
}

impl From<CalendarRsvpScope> for proto::CalendarRsvpScope {
    fn from(scope: CalendarRsvpScope) -> Self {
        use proto::calendar_rsvp_scope::Scope;
        Self {
            scope: Some(match scope {
                CalendarRsvpScope::All => Scope::All(proto::AllScope {}),
                CalendarRsvpScope::ThisEvent { recurrence_id } => {
                    Scope::ThisEvent(proto::ThisEventScope { recurrence_id })
                }
            }),
        }
    }
}

impl TryFrom<proto::CalendarRsvpScope> for CalendarRsvpScope {
    type Error = ConversionError;

    fn try_from(scope: proto::CalendarRsvpScope) -> Result<Self, ConversionError> {
        use proto::calendar_rsvp_scope::Scope;
        match required(scope.scope, "scope")? {
            Scope::All(_) => Ok(Self::All),
            Scope::ThisEvent(this) => Ok(Self::ThisEvent {
                recurrence_id: non_empty(this.recurrence_id, "recurrence_id")?,
            }),
        }
    }
}
