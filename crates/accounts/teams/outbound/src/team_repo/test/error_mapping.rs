use super::*;

#[test]
fn row_not_found_retains_each_repository_error_meaning() {
    assert!(matches!(
        team_error(sqlx::Error::RowNotFound),
        TeamError::TeamDoesNotExist
    ));
    assert!(matches!(
        create_team_error(sqlx::Error::RowNotFound),
        CreateTeamError::StorageLayerError(error)
            if matches!(error.downcast_ref::<sqlx::Error>(), Some(sqlx::Error::RowNotFound))
    ));
    assert!(matches!(
        toggle_auto_join_error(sqlx::Error::RowNotFound),
        ToggleAutoJoinDomainError::TeamError(TeamError::TeamDoesNotExist)
    ));
}
