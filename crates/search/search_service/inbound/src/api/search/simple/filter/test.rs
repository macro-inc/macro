use super::*;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use search_service_core::email_search::{MAX_EMAIL_PROJECTS, reject_unsupported_email_filters};

/// The request error the unified search answers with for `filters`, if any.
fn rejection(filters: &item_filters::EmailFilters) -> Result<(), SearchError> {
    reject_unsupported_email_filters(filters).map_err(SearchError::from)
}

#[test]
fn search_rejects_the_crm_email_filters_with_a_bad_request() {
    for (filters, field) in [
        (
            item_filters::EmailFilters {
                crm_domains: vec!["example.com".into()],
                ..Default::default()
            },
            "crm_domains",
        ),
        (
            item_filters::EmailFilters {
                crm_addresses: vec!["someone@example.com".into()],
                ..Default::default()
            },
            "crm_addresses",
        ),
    ] {
        let error = rejection(&filters).unwrap_err();
        assert!(error.to_string().contains(field));
        assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
    }
}

#[test]
fn search_accepts_email_filters_it_applies() {
    let filters = item_filters::EmailFilters {
        project_ids: vec!["folder".into()],
        ..Default::default()
    };
    assert!(rejection(&filters).is_ok());
}

#[test]
fn search_rejects_more_folders_than_it_scopes_to() {
    let filters = item_filters::EmailFilters {
        project_ids: (0..=MAX_EMAIL_PROJECTS).map(|n| n.to_string()).collect(),
        ..Default::default()
    };
    let error = rejection(&filters).unwrap_err();
    assert!(error.to_string().contains("project_ids"));
    assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
}
