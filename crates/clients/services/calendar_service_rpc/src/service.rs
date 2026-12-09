//! The internal API as Rust traits: what the calendar service implements
//! (served by [`crate::server`]) and what the client implements
//! ([`crate::client::CalendarRpcClient`]). One trait per gRPC service.

use std::future::Future;

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::api::{
    Booking, BookingChange, BookingInsights, CalendarColor, CalendarEvent, CalendarJoinRequest,
    CreateEventParams, DeleteEventParams, InsightQuery, InviteGuestsParams, MacroUserIdStr,
    Profile, RespondToEventParams, Slot, UpdateEventParams, VisibleCalendar,
};
use crate::errors::CallError;

/// User-initiated calendar mutations served on behalf of an explicit acting
/// user.
pub trait CalendarMutations: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Create an event (optionally carrying a Macro call) on behalf of
    /// `acting_user`. Not idempotent: sent once per call.
    fn create_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: CreateEventParams,
    ) -> impl Future<Output = Result<CalendarEvent, Self::Error>> + Send;

    /// List calendars visible to `acting_user`.
    fn list_visible_calendars(
        &self,
        acting_user: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<VisibleCalendar>, Self::Error>> + Send;

    /// Set or clear `acting_user`'s local color for `calendar_id`.
    fn set_calendar_color(
        &self,
        acting_user: MacroUserIdStr<'static>,
        calendar_id: Uuid,
        color: Option<CalendarColor>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Patch an event (optionally switching it to a Macro call). Sent once
    /// when `params.macro_call` is true.
    fn update_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: UpdateEventParams,
    ) -> impl Future<Output = Result<CalendarEvent, Self::Error>> + Send;

    /// Delete an event (all, one occurrence, or this and following).
    fn delete_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: DeleteEventParams,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Set `acting_user`'s RSVP on an event.
    fn respond_to_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: RespondToEventParams,
    ) -> impl Future<Output = Result<CalendarEvent, Self::Error>> + Send;

    /// Add guests to an event without touching existing guests. Not
    /// idempotent: sent once per call.
    fn invite_guests(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: InviteGuestsParams,
    ) -> impl Future<Output = Result<CalendarEvent, Self::Error>> + Send;

    /// Add a private snapshot of a channel-shared event to one of
    /// `acting_user`'s Google calendars. Not idempotent: sent once per call.
    fn copy_shared_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
    ) -> impl Future<Output = Result<CalendarEvent, Self::Error>> + Send;

    /// Accept or decline a channel member's join request. Not idempotent:
    /// sent once per call.
    fn respond_to_join_request(
        &self,
        acting_user: MacroUserIdStr<'static>,
        request_id: Uuid,
        accept: bool,
    ) -> impl Future<Output = Result<CalendarJoinRequest, Self::Error>> + Send;
}

/// Authorized scheduling administration served on behalf of an explicit acting
/// user.
pub trait SchedulingAdministration: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Read personal or team scheduling settings without creating them.
    fn get_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
    ) -> impl Future<Output = Result<Profile, Self::Error>> + Send;

    /// Save personal or team scheduling settings at the revision they were read.
    fn save_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        profile: Profile,
    ) -> impl Future<Output = Result<Profile, Self::Error>> + Send;

    /// Read authorized bookings in a half-open UTC range.
    fn list_bookings_in_range(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Booking>, Self::Error>> + Send;

    /// Compute filtered booking metrics for current and preceding local periods.
    fn get_booking_insights(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        query: InsightQuery,
    ) -> impl Future<Output = Result<BookingInsights, Self::Error>> + Send;

    /// Apply a booking lifecycle change. Not idempotent: sent once per call.
    fn change_booking(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        change: BookingChange,
    ) -> impl Future<Output = Result<Booking, Self::Error>> + Send;

    /// Discover available replacement start times for a booking on `date`.
    fn list_host_replacement_slots(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        date: NaiveDate,
    ) -> impl Future<Output = Result<Vec<Slot>, Self::Error>> + Send;
}
