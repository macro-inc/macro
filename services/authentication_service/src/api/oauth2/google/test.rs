use axum::http::header::LOCATION;
use reqwest::StatusCode;
use url::Url;
use uuid::Uuid;

use super::{
    GoogleLinkError, PartialGrantDisposition, link_error_response, mailbox_grant_missing,
    mailbox_not_granted_response, partial_grant_disposition, pending_link_missing,
    resolved_granted_scopes,
};

const GMAIL: &str = "https://www.googleapis.com/auth/gmail.modify";
const CALENDAR: &str = "https://www.googleapis.com/auth/calendar.events";

#[test]
fn uses_requested_scopes_when_google_omits_an_unchanged_scope_field() {
    let requested = vec![GMAIL.to_string(), CALENDAR.to_string()];

    assert_eq!(resolved_granted_scopes("", requested.clone()), requested);
}

#[test]
fn uses_google_scope_field_when_the_grant_differs_from_the_request() {
    let requested = vec!["requested".to_string()];

    assert_eq!(
        resolved_granted_scopes("calendar gmail", requested),
        vec!["calendar".to_string(), "gmail".to_string()]
    );
}

#[test]
fn a_consent_that_asked_for_the_mailbox_must_grant_it() {
    let requested = vec![GMAIL.to_string(), CALENDAR.to_string()];

    assert!(mailbox_grant_missing(&requested, &[CALENDAR.to_string()]));
    assert!(mailbox_grant_missing(&requested, &[]));
    assert!(!mailbox_grant_missing(
        &requested,
        &[CALENDAR.to_string(), GMAIL.to_string()]
    ));
    assert!(
        !mailbox_grant_missing(&[CALENDAR.to_string()], &[CALENDAR.to_string()]),
        "a calendar upgrade never asks for the mailbox"
    );
}

#[test]
fn a_refused_consent_returns_to_the_app_with_the_error() {
    let link_id = Uuid::parse_str("0192b8a0-6a2e-7c3e-9b1f-4d5e6f708192").unwrap();

    let response = mailbox_not_granted_response(
        Some("https://macro.com/app/inbox-link-callback?view=all&email_link_error=cancelled"),
        &link_id,
    );

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[LOCATION].to_str().unwrap().to_owned();
    let query: Vec<(String, String)> = Url::parse(&location)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect();
    assert_eq!(
        query,
        vec![
            ("view".into(), "all".into()),
            ("link_id".into(), link_id.to_string()),
            ("email_link_error".into(), "gmail_not_granted".into()),
            ("provider".into(), "gmail".into()),
        ]
    );
}

#[test]
fn a_refused_consent_without_a_return_url_keeps_the_error_body() {
    let response = mailbox_not_granted_response(None, &Uuid::now_v7());

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn a_refused_grant_is_revoked_when_no_inbox_works_on_it() {
    assert_eq!(
        partial_grant_disposition(None),
        PartialGrantDisposition::Revoke,
        "an account with no inbox loses nothing"
    );
    assert_eq!(
        partial_grant_disposition(Some(true)),
        PartialGrantDisposition::Revoke,
        "an inbox whose grant already stopped yielding tokens loses nothing"
    );
}

#[test]
fn a_refused_grant_keeps_a_working_inbox_grant() {
    assert_eq!(
        partial_grant_disposition(Some(false)),
        PartialGrantDisposition::Keep,
        "revoking would take the whole grant, and with it the inbox's mail and calendar sync"
    );
}

fn redirect_query(response: axum::response::Response) -> Vec<(String, String)> {
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[LOCATION].to_str().unwrap().to_owned();
    Url::parse(&location)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

#[test]
fn a_link_released_while_its_callback_ran_returns_to_the_app_as_expired() {
    let link_id = Uuid::parse_str("0192b8a0-6a2e-7c3e-9b1f-4d5e6f708192").unwrap();

    let response = link_error_response(
        Some("https://macro.com/app/inbox-link-callback"),
        &link_id,
        GoogleLinkError::Released,
    );

    assert_eq!(
        redirect_query(response),
        vec![
            ("link_id".into(), link_id.to_string()),
            ("email_link_error".into(), "expired".into()),
            ("provider".into(), "gmail".into()),
        ]
    );
}

#[test]
fn a_link_that_failed_returns_to_the_app_without_the_error_text() {
    let link_id = Uuid::now_v7();

    let response = link_error_response(
        Some("https://macro.com/app/inbox-link-callback"),
        &link_id,
        GoogleLinkError::Failed(
            StatusCode::INTERNAL_SERVER_ERROR,
            "unable to exchange code for tokens".into(),
        ),
    );

    assert_eq!(
        redirect_query(response),
        vec![
            ("link_id".into(), link_id.to_string()),
            ("email_link_error".into(), "failed".into()),
            ("provider".into(), "gmail".into()),
        ]
    );
}

#[test]
fn a_failed_link_without_a_return_url_keeps_the_error_body() {
    let failed = link_error_response(
        None,
        &Uuid::now_v7(),
        GoogleLinkError::Failed(StatusCode::INTERNAL_SERVER_ERROR, "unable".into()),
    );
    let released = link_error_response(None, &Uuid::now_v7(), GoogleLinkError::Released);

    assert_eq!(failed.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(released.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn only_a_missing_pending_row_counts_as_released() {
    assert!(pending_link_missing(&sqlx::Error::RowNotFound.into()));
    assert!(!pending_link_missing(&sqlx::Error::PoolTimedOut.into()));
    assert!(!pending_link_missing(&anyhow::anyhow!(
        "unable to link user"
    )));
}
