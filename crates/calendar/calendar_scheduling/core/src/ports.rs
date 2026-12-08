//! Persistence and calendar capabilities required by scheduling policy.
use super::models::*;
use chrono::{DateTime, Utc};
use std::future::Future;
use uuid::Uuid;

/// Scheduling's durable store. Reservations are atomic across all profiles and hosts.
pub trait Repository: Send + Sync + 'static {
    /// Consume a shared per-profile public API budget, failing closed on storage errors.
    fn consume_budget(
        &self,
        profile: Uuid,
        budget: PublicBudget,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    /// Atomically claim one overdue operation and increment its completion fence.
    fn claim_recovery(&self) -> impl Future<Output = Result<Option<BookingRecord>, Error>> + Send;
    /// Read a profile, including its ownership boundary.
    fn profile(&self, id: Uuid)
    -> impl Future<Output = Result<Option<OwnedProfile>, Error>> + Send;
    /// Create or compare-and-swap a profile at its supplied revision.
    fn save_profile(
        &self,
        profile: OwnedProfile,
    ) -> impl Future<Output = Result<Profile, Error>> + Send;
    /// List every profile booking in a half-open range, or fail explicitly on overflow.
    fn bookings(
        &self,
        profile: Uuid,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<BookingRecord>, Error>> + Send;
    /// Count active assignments per candidate host without loading booking records.
    fn host_booking_counts(
        &self,
        profile: Uuid,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> impl Future<Output = Result<std::collections::BTreeMap<String, i64>, Error>> + Send;
    /// Read all active host claims, including those owned by other profiles.
    fn busy(
        &self,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude: Option<Uuid>,
    ) -> impl Future<Output = Result<Vec<BusyRange>, Error>> + Send;
    /// Count the bookings that take a place in an event type's daily limit on
    /// `[start, end)`: live bookings starting then, and moves out of that day
    /// still waiting on the calendar's first answer, since a refusal puts them
    /// back. `exclude` leaves out the booking being moved.
    fn daily_bookings(
        &self,
        profile: Uuid,
        event_type: Uuid,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude: Option<Uuid>,
    ) -> impl Future<Output = Result<i64, Error>> + Send;
    /// Reserve host ranges atomically; enforce the daily limit and idempotency.
    fn reserve(
        &self,
        record: BookingRecord,
        limit: Option<u16>,
        day_start: DateTime<Utc>,
        day_end: DateTime<Utc>,
    ) -> impl Future<Output = Result<BookingRecord, Error>> + Send;
    /// Load a booking by identity.
    fn booking(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<BookingRecord>, Error>> + Send;
    /// Resolve a retry before rechecking the now-occupied slot.
    fn booking_request(
        &self,
        request: Uuid,
    ) -> impl Future<Output = Result<Option<BookingRecord>, Error>> + Send;
    /// Atomically protect both old and new ranges while a reschedule is processed.
    fn move_booking(
        &self,
        record: BookingRecord,
        expected: BookingStatus,
        day_start: DateTime<Utc>,
        day_end: DateTime<Utc>,
    ) -> impl Future<Output = Result<BookingRecord, Error>> + Send;
    /// Compare-and-swap a booking and release cancelled claims in the same transaction.
    fn update_booking(
        &self,
        record: BookingRecord,
        expected: BookingStatus,
    ) -> impl Future<Output = Result<BookingRecord, Error>> + Send;
}
/// Calendar adapter, implemented with the existing calendar domain services.
pub trait Calendars: Send + Sync + 'static {
    /// Select and pin the organizer's writable primary calendar before
    /// reserving: `inbox`'s, when the link books on a chosen connected inbox,
    /// and never another inbox's in its place.
    fn creation_calendar(
        &self,
        host: &str,
        inbox: Option<Uuid>,
    ) -> impl Future<Output = Result<Uuid, Error>> + Send;
    /// Load authoritative busy time, failing closed for disconnected or
    /// syncing hosts and when no calendar can take the booking (`inbox`'s,
    /// when the link books on a chosen connected inbox).
    fn busy(
        &self,
        hosts: &[String],
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        exclude_event: Option<Uuid>,
        inbox: Option<Uuid>,
    ) -> impl Future<Output = Result<Vec<BusyRange>, Error>> + Send;
    /// Create the organizer's provider event and invite all assigned hosts and the booker.
    fn create(
        &self,
        record: &BookingRecord,
        event: &EventType,
    ) -> impl Future<Output = Result<(Uuid, String), Error>> + Send;
    /// Cancel the provider event, notifying attendees through the calendar integration.
    fn cancel(&self, record: &BookingRecord) -> impl Future<Output = Result<(), Error>> + Send;
    /// Move an existing provider event without creating a second invitation.
    fn reschedule(&self, record: &BookingRecord) -> impl Future<Output = Result<(), Error>> + Send;
}
/// Membership facts supplied by Macro's teams domain.
pub trait Directory: Send + Sync + 'static {
    /// Teams the authenticated user currently belongs to, for booking-link discovery.
    fn user_teams(&self, user: &str) -> impl Future<Output = Result<Vec<Uuid>, Error>> + Send;
    /// All current members, including the owner.
    fn members(&self, team: Uuid) -> impl Future<Output = Result<Vec<TeamMember>, Error>> + Send;
    /// The person's name, absent when they have not set one.
    fn user_name(&self, user: &str) -> impl Future<Output = Result<Option<String>, Error>> + Send;
    /// The team's name, absent when the team no longer exists.
    fn team_name(&self, team: Uuid) -> impl Future<Output = Result<Option<String>, Error>> + Send;
}

/// Read-only calendar readiness needed to attach an existing booking link.
/// Authoring hosts need no provider write or creation-recovery capability.
pub trait AttachmentReadiness: Send + Sync + 'static {
    /// Require a connected writable primary calendar (`inbox`'s, when the
    /// link books on a chosen connected inbox) and complete sync.
    fn ready(
        &self,
        host: &str,
        inbox: Option<Uuid>,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

/// The connected accounts a host's personal links can book on.
pub trait BookingAccounts: Send + Sync + 'static {
    /// The host's connected inboxes whose primary calendar they can write.
    fn booking_accounts(
        &self,
        host: &str,
    ) -> impl Future<Output = Result<Vec<super::booking_link_models::BookingAccount>, Error>> + Send;
}
