#![cfg(feature = "axum")]

use entity_access::domain::models::AccessError;
use std::error::Error;
use teams_core::model::TeamError;
use teams_inbound::axum_router::TeamHttpError;

#[test]
fn access_error_cause_remains_typed_through_the_http_boundary() {
    let domain = TeamError::AccessError(AccessError::Unauthorized);
    let display = domain.to_string();
    let wrapped = TeamHttpError::from(domain);
    let error: &(dyn Error + Send + Sync) = &wrapped;
    assert_eq!(error.to_string(), display);
    let cause = error.source().expect("access cause remains available");
    assert!(matches!(
        cause.downcast_ref::<AccessError>(),
        Some(AccessError::Unauthorized)
    ));
}
