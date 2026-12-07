use axum::http::StatusCode;

use super::{CalendarJoinRequestApiError, CalendarJoinRequestErrorCode};
use calendar_events_core::ports::CalendarJoinRequestError;

#[test]
fn domain_failures_map_to_their_statuses_and_codes() {
    let cases = [
        (
            CalendarJoinRequestError::NotFound,
            StatusCode::NOT_FOUND,
            CalendarJoinRequestErrorCode::NotFound,
        ),
        (
            CalendarJoinRequestError::AlreadyOnCalendar,
            StatusCode::CONFLICT,
            CalendarJoinRequestErrorCode::AlreadyOnCalendar,
        ),
        (
            CalendarJoinRequestError::SharerCannotInvite,
            StatusCode::CONFLICT,
            CalendarJoinRequestErrorCode::SharerCannotInvite,
        ),
        (
            CalendarJoinRequestError::Declined,
            StatusCode::CONFLICT,
            CalendarJoinRequestErrorCode::RequestDeclined,
        ),
        (
            CalendarJoinRequestError::Internal(rootcause::report!("db down")),
            StatusCode::INTERNAL_SERVER_ERROR,
            CalendarJoinRequestErrorCode::Internal,
        ),
    ];
    for (error, status, code) in cases {
        let api = CalendarJoinRequestApiError::from(error);
        assert_eq!(api.status, status);
        assert_eq!(api.code, code);
    }
}
