use axum::http::StatusCode;
use upstream_error::{UpstreamError, UpstreamFailure};

use super::*;

#[test]
fn each_failure_keeps_its_rest_status() {
    let cases = [
        (GoogleTokenError::NoLink, StatusCode::NOT_FOUND),
        (GoogleTokenError::Refused, StatusCode::FORBIDDEN),
        (
            GoogleTokenError::Upstream(UpstreamError {
                service: "Google",
                failure: UpstreamFailure::Unavailable,
            }),
            StatusCode::SERVICE_UNAVAILABLE,
        ),
        (
            GoogleTokenError::ProviderLookup,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (GoogleTokenError::Links, StatusCode::INTERNAL_SERVER_ERROR),
        (GoogleTokenError::Refresh, StatusCode::INTERNAL_SERVER_ERROR),
    ];

    for (error, status) in cases {
        assert_eq!(error_response(error).status(), status);
    }
}
