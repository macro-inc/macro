use axum::{
    http::{StatusCode, header::LOCATION},
    response::Response,
};
use chrono::Utc;
use url::Url;
use uuid::Uuid;

use super::{LinkFailure, failure_response, link_failure};
use crate::domain::microsoft::MicrosoftAuthError;

const RETURN_URL: &str = "https://macro.com/app/inbox-link-callback?view=all";

fn link_id() -> Uuid {
    Uuid::parse_str("0192b8a0-6a2e-7c3e-9b1f-4d5e6f708192").unwrap()
}

fn redirect_query(response: Response) -> Vec<(String, String)> {
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[LOCATION].to_str().unwrap().to_owned();
    Url::parse(&location)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

#[test]
fn each_failure_after_consent_has_an_outcome_the_app_explains() {
    assert_eq!(
        link_failure(&MicrosoftAuthError::InvalidAttempt),
        LinkFailure::Lapsed
    );
    assert_eq!(
        link_failure(&MicrosoftAuthError::MissingPermissions),
        LinkFailure::AdminConsentRequired
    );
    assert_eq!(
        link_failure(&MicrosoftAuthError::OwnershipConflict),
        LinkFailure::IdentityConflict
    );
    for error in [
        MicrosoftAuthError::PaymentRequired,
        MicrosoftAuthError::NotConfigured,
        MicrosoftAuthError::TooManyAttempts {
            retry_at: Utc::now(),
        },
        MicrosoftAuthError::ReauthorizationRequired,
        MicrosoftAuthError::Busy,
        MicrosoftAuthError::Unavailable,
        MicrosoftAuthError::InvalidIdentity,
    ] {
        assert_eq!(link_failure(&error), LinkFailure::Failed, "{error}");
    }
}

#[test]
fn a_failed_link_returns_to_the_app_with_the_error() {
    for (error, code) in [
        (MicrosoftAuthError::InvalidAttempt, "expired"),
        (
            MicrosoftAuthError::MissingPermissions,
            "admin_consent_required",
        ),
        (MicrosoftAuthError::OwnershipConflict, "identity_conflict"),
        (MicrosoftAuthError::Unavailable, "failed"),
    ] {
        let response = failure_response(Some(RETURN_URL), &link_id(), error);

        assert_eq!(
            redirect_query(response),
            vec![
                ("view".into(), "all".into()),
                ("link_id".into(), link_id().to_string()),
                ("email_link_error".into(), code.into()),
                ("provider".into(), "outlook".into()),
            ]
        );
    }
}

#[test]
fn a_failed_link_without_a_return_url_keeps_the_error_body() {
    let response = failure_response(None, &link_id(), MicrosoftAuthError::OwnershipConflict);

    assert_eq!(response.status(), StatusCode::CONFLICT);
}

#[test]
fn a_return_url_outside_the_app_keeps_the_error_body() {
    let response = failure_response(
        Some("https://example.com/inbox-link-callback"),
        &link_id(),
        MicrosoftAuthError::MissingPermissions,
    );

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}
