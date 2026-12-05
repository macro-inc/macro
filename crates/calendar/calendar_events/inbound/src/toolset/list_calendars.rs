//! ListCalendars tool for enumerating the calendars a user can see.

use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{CalendarToolContext, mutation_tool_error};
use calendar_events_core::ports::{
    CalendarMutationService, CalendarOccurrenceService, MeetingLinkProvider,
};

/// A calendar surfaced to the AI.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolCalendar {
    /// Provider hosting this calendar.
    pub provider: calendar_events_core::models::CalendarProvider,
    /// Supported conference, recurrence, reminder, and RSVP operations.
    pub capabilities: calendar_events_core::models::CalendarCapabilities,
    /// Calendar id; pass as `calendarId` to CreateCalendarEvent to target
    /// this calendar. Not a mentionable entity: never put it in a mention
    /// tag — only individual calendar events can be mentioned.
    pub calendar_id: uuid::Uuid,
    /// Provider display name.
    pub name: String,
    /// Connected inbox address syncing the calendar. It stays the user's own
    /// address on a colleague's calendar, so it never says whose it is.
    pub email_address: String,
    /// Whether this is its account's primary calendar — the default target
    /// for created events.
    pub is_primary: bool,
    /// Whether events can be created and modified on this calendar.
    pub is_writable: bool,
    /// Whether the account subscribes to this calendar as a feed: Google's
    /// holidays and birthdays calendars, a calendar added by URL in Google,
    /// or one subscribed from the web in Outlook.
    pub is_subscription: bool,
    /// Whether this calendar counts toward the user's busy time. Only these
    /// are the user's own schedule; false does not say whose calendar it is.
    pub contributes_to_availability: bool,
}

/// Response from the ListCalendars tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListCalendarsToolResponse {
    /// The calendars the user can see, primaries and writables first.
    pub calendars: Vec<ToolCalendar>,
    /// A human-readable summary of the calendars.
    pub summary: String,
}

/// List the calendars the user can access.
#[derive(Debug, Deserialize, JsonSchema, Clone, Default)]
#[schemars(
    title = "ListCalendars",
    description = "\
List the calendars the user can see across their connected inboxes, with each calendar's \
`calendarId`, display name, syncing inbox address, provider, capabilities, and whether it is \
primary, writable, a subscription and part of the user's busy time.\n\
\n\
Not every calendar here is the user's. `emailAddress` is the account syncing a calendar, so a \
colleague's calendar reports the user's own address, and being writable or not primary proves \
nothing either way. `contributesToAvailability` marks the calendars that are the user's \
schedule. Call any other by its name, say whose it is when the name shows that, and otherwise \
say you cannot tell. Call a calendar with `isSubscription` a subscription the account follows \
(Google's holidays and birthdays, or a calendar added by URL or from the web); the flag does not \
say who keeps it.\n\
\n\
Use this before CreateCalendarEvent when the user wants an event on a specific non-default \
calendar (e.g. \"add it to my work calendar\") so you can pass the exact `calendarId`. Most \
users have a single primary calendar, in which case CreateCalendarEvent targets it by default \
and you do not need this tool unless choosing conference or other provider-dependent behavior. \
Check `capabilities` before requesting a conference, removing one, or using custom recurrence. \
An empty result means no calendar is connected."
)]
pub struct ListCalendars {}

impl ToolAnnotated for ListCalendars {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("List calendars");
}

#[async_trait]
impl<M, O, L> AsyncTool<CalendarToolContext<M, O, L>> for ListCalendars
where
    M: CalendarMutationService,
    O: CalendarOccurrenceService,
    L: MeetingLinkProvider,
{
    type Output = ListCalendarsToolResponse;

    #[tracing::instrument(skip_all, fields(user_id=?request_context.user_id), err)]
    async fn call(
        &self,
        service_context: ServiceContext<CalendarToolContext<M, O, L>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!("List calendars");

        let requester_id = request_context.user_id.to_string();
        let calendars = service_context
            .mutations
            .list_visible_calendars(&requester_id)
            .await
            .map_err(|error| mutation_tool_error("list calendars", error))?;

        let calendars: Vec<ToolCalendar> = calendars
            .into_iter()
            .map(|calendar| ToolCalendar {
                provider: calendar.provider,
                capabilities: calendar.capabilities,
                calendar_id: calendar.id,
                name: calendar.name,
                email_address: calendar.email_address,
                is_primary: calendar.is_primary,
                is_writable: calendar.is_writable,
                is_subscription: calendar.is_subscription,
                contributes_to_availability: calendar.contributes_to_availability,
            })
            .collect();

        let summary = match calendars.len() {
            0 => "No calendars are connected.".to_string(),
            1 => "Found 1 calendar.".to_string(),
            count => format!("Found {count} calendars."),
        };

        Ok(ListCalendarsToolResponse { calendars, summary })
    }
}
