//! Who may call what. A caller is the Macro service its mTLS certificate
//! names (a URI SAN `spiffe://macro.com/<env>/<service>`, issued by the
//! internal CA); each RPC lists the services that use it.

/// A Macro service that calls the calendar service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum CallerService {
    /// `document-storage-service` (GraphQL mutations and ChannelBot tools).
    DocumentStorageService,
    /// `agent-harness-service` (cognition and agent tools).
    AgentHarnessService,
}

/// The scheme and trust domain of every caller identity.
const IDENTITY_PREFIX: &str = "spiffe://macro.com/";

/// An identity that names no caller.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} names no calling service")]
pub struct UnknownCaller(pub String);

impl CallerService {
    /// The service named by a certificate in the local, dev or prd environment.
    /// Each environment uses its own CA.
    pub fn from_identity(identity: &str) -> Result<Self, UnknownCaller> {
        use nom::Parser;
        use nom::branch::alt;
        use nom::bytes::complete::tag;
        use nom::combinator::{all_consuming, rest};
        use nom::sequence::preceded;

        let environment = alt((tag("local"), tag("dev"), tag("prd")));
        let mut parser = all_consuming(preceded(
            (tag(IDENTITY_PREFIX), environment, tag("/")),
            rest,
        ));
        let parsed: nom::IResult<&str, &str> = parser.parse(identity);
        parsed
            .ok()
            .and_then(|(_, service)| service.parse().ok())
            .ok_or_else(|| UnknownCaller(identity.to_owned()))
    }
}

/// One RPC of the internal API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumIter, strum::IntoStaticStr)]
pub enum Rpc {
    /// `CalendarMutations.CreateEvent`.
    CreateEvent,
    /// `CalendarMutations.ListVisibleCalendars`.
    ListVisibleCalendars,
    /// `CalendarMutations.SetCalendarColor`.
    SetCalendarColor,
    /// `CalendarMutations.UpdateEvent`.
    UpdateEvent,
    /// `CalendarMutations.DeleteEvent`.
    DeleteEvent,
    /// `CalendarMutations.RespondToEvent`.
    RespondToEvent,
    /// `CalendarMutations.InviteGuests`.
    InviteGuests,
    /// `CalendarMutations.CopySharedEvent`.
    CopySharedEvent,
    /// `CalendarMutations.RespondToJoinRequest`.
    RespondToJoinRequest,
    /// `SchedulingAdministration.GetSettings`.
    GetSettings,
    /// `SchedulingAdministration.SaveSettings`.
    SaveSettings,
    /// `SchedulingAdministration.ListBookingsInRange`.
    ListBookingsInRange,
    /// `SchedulingAdministration.GetBookingInsights`.
    GetBookingInsights,
    /// `SchedulingAdministration.ChangeBooking`.
    ChangeBooking,
    /// `SchedulingAdministration.ListHostReplacementSlots`.
    ListHostReplacementSlots,
}

impl Rpc {
    /// Whether `caller` may make this call.
    pub fn allows(self, caller: CallerService) -> bool {
        use CallerService::{AgentHarnessService, DocumentStorageService};
        let callers: &[CallerService] = match self {
            // Both `document-storage-service` (GraphQL + ChannelBot tools) and
            // `agent-harness-service` (cognition + agent tools) invoke calendar
            // mutations and scheduling administration.
            Self::CreateEvent
            | Self::ListVisibleCalendars
            | Self::SetCalendarColor
            | Self::UpdateEvent
            | Self::DeleteEvent
            | Self::RespondToEvent
            | Self::InviteGuests
            | Self::CopySharedEvent
            | Self::RespondToJoinRequest
            | Self::GetSettings
            | Self::SaveSettings
            | Self::ListBookingsInRange
            | Self::GetBookingInsights
            | Self::ChangeBooking
            | Self::ListHostReplacementSlots => &[DocumentStorageService, AgentHarnessService],
        };
        callers.contains(&caller)
    }
}

#[cfg(test)]
mod test;
