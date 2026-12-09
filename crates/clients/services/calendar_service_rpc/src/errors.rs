//! The API's error codes, how each travels over gRPC, and the errors the
//! SDK's implementations fail with.

use macro_rpc::error::{ErrorCodes, RpcError};
use tonic::Code;

/// Why the calendar service refused or failed a call. Its string form is its
/// `ErrorInfo` reason.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumString,
    strum::EnumIter,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// The event, calendar, join request, profile, link, or booking does not
    /// exist or is not visible to the acting user.
    NotFound,
    /// The targeted occurrence does not exist on the recurring event at the
    /// provider; the local projection was refreshed to match.
    OccurrenceNotFound,
    /// The containing calendar prohibits mutation.
    ReadOnly,
    /// No connected calendar can accept new events.
    NoWritableCalendar,
    /// The connected account is not an attendee of the event.
    NotAttendee,
    /// Only the organizer may change the event's guest policy.
    NotOrganizer,
    /// Only the organizer may invite guests to this event.
    GuestsCannotInvite,
    /// Guests cannot be added while the organizer hides the guest list.
    GuestListHidden,
    /// The organizer does not let guests change the event's details.
    GuestsCannotModify,
    /// The meeting is already on one of the acting user's calendars.
    AlreadyOnCalendar,
    /// The acting user has a pending or accepted join request for this event.
    JoinRequestOpen,
    /// The provider refused to add a copy of the event to the calendar.
    CopyRefused,
    /// The event is a snapshot of a shared meeting.
    Snapshot,
    /// The request was invalid or malformed.
    InvalidInput,
    /// The calendar grant must be re-authorized.
    ReauthRequired,
    /// The calendar provider rejected the mutation permanently.
    ProviderRejected,
    /// A transient mutation failure; the caller may retry.
    Retryable,
    /// The provider applied the mutation but local persistence lagged.
    PersistFailed,
    /// The Macro call for the event could not be created; nothing was written.
    MacroCallFailed,
    /// The acting user lacks membership or administrative permission.
    Forbidden,
    /// Stale revision or slot no longer available.
    Conflict,
    /// A host's calendar is unavailable or still syncing.
    CalendarUnavailable,
    /// A host's calendar permanently refused the booking change.
    CalendarRejected,
    /// Scheduling request budget is exhausted.
    RateLimited,
    /// Calendar sync is turned off via the `calendar_sync_enabled` switch.
    CalendarSyncDisabled,
    /// The service or backing dependency is temporarily unavailable.
    Unavailable,
}

/// The API's [`ErrorCodes`]: each [`ErrorCode`] as a gRPC code, its
/// `ErrorInfo` reason in the `calendar-service.macro.com` domain.
#[derive(Debug)]
pub struct CalendarErrors;

impl ErrorCodes for CalendarErrors {
    type Code = ErrorCode;

    const DOMAIN: &'static str = "calendar-service.macro.com";

    fn grpc_code(code: ErrorCode) -> Code {
        match code {
            ErrorCode::NotFound | ErrorCode::OccurrenceNotFound => Code::NotFound,
            ErrorCode::ReadOnly
            | ErrorCode::NotOrganizer
            | ErrorCode::GuestsCannotInvite
            | ErrorCode::GuestListHidden
            | ErrorCode::GuestsCannotModify
            | ErrorCode::Snapshot
            | ErrorCode::ReauthRequired
            | ErrorCode::Forbidden => Code::PermissionDenied,
            ErrorCode::NoWritableCalendar
            | ErrorCode::NotAttendee
            | ErrorCode::JoinRequestOpen
            | ErrorCode::CopyRefused
            | ErrorCode::ProviderRejected
            | ErrorCode::CalendarRejected
            | ErrorCode::CalendarSyncDisabled => Code::FailedPrecondition,
            ErrorCode::AlreadyOnCalendar => Code::AlreadyExists,
            ErrorCode::Conflict => Code::Aborted,
            ErrorCode::InvalidInput => Code::InvalidArgument,
            ErrorCode::RateLimited => Code::ResourceExhausted,
            ErrorCode::Retryable
            | ErrorCode::MacroCallFailed
            | ErrorCode::CalendarUnavailable
            | ErrorCode::Unavailable => Code::Unavailable,
            ErrorCode::PersistFailed => Code::Internal,
        }
    }

    fn invalid_argument() -> ErrorCode {
        ErrorCode::InvalidInput
    }
}

/// What the service implementation answers: a code and a message for the
/// caller's logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ErrorResponse {
    /// Why.
    pub code: ErrorCode,
    /// Detail for logs and operators; never event content or a user id.
    pub message: String,
}

impl ErrorResponse {
    /// An error with `code` and `message`.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// A gRPC call to the calendar service that failed.
pub type CalendarRpcError = RpcError<CalendarErrors>;

/// What a caller needs of any implementation's error: the service's
/// [`ErrorCode`] and its message, when it answered one.
pub trait CallError: std::error::Error + Send + Sync + 'static {
    /// The service's code, when it answered one.
    fn code(&self) -> Option<ErrorCode>;
}

impl CallError for ErrorResponse {
    fn code(&self) -> Option<ErrorCode> {
        Some(self.code)
    }
}

impl CallError for CalendarRpcError {
    fn code(&self) -> Option<ErrorCode> {
        RpcError::code(self)
    }
}
