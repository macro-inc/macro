use super::*;

#[test]
fn hidden_and_missing_projects_look_alike() {
    assert!(matches!(
        access_error(AccessError::Unauthorized),
        SessionProjectError::ProjectNotFound
    ));
    assert!(matches!(
        access_error(AccessError::NotFound("initiative")),
        SessionProjectError::ProjectNotFound
    ));
    assert!(matches!(
        initiative_error(InitiativeError::NotFound),
        SessionProjectError::ProjectNotFound
    ));
    assert!(matches!(
        initiative_error(InitiativeError::Internal(rootcause::report!(
            "database down"
        ))),
        SessionProjectError::Unavailable(_)
    ));
}
