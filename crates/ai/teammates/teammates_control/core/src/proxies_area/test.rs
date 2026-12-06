use super::*;

#[test]
fn a_contended_import_is_a_conflict_and_a_refusal_stays_refused() {
    assert!(matches!(
        admin_error(ProxyAdminError::Pool(TeamAgentError::ImportContended)),
        AdminError::Conflict { .. }
    ));
    assert!(matches!(
        admin_error(ProxyAdminError::Pool(TeamAgentError::Forbidden("no"))),
        AdminError::Refused { .. }
    ));
    assert_eq!(
        admin_error(ProxyAdminError::Pool(TeamAgentError::NotFound)),
        AdminError::Internal
    );
}
