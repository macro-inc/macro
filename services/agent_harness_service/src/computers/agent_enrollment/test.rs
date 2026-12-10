use macro_user_id::user_id::MacroUserIdStr;

use super::*;

#[test]
fn the_guest_environment_rejects_malformed_rpc_enrollments() {
    let user = MacroUserIdStr::try_from_email("agent@example.com").unwrap();
    for (key, value) in [("invalid-key", "example"), ("AGENT_KEY", "two\nlines")] {
        let enrollment =
            RpcEnrollment::new(user.clone(), [(key.to_owned(), value.to_owned())].into());
        assert_eq!(
            guest_enrollment(enrollment),
            Err(AgentEnrollmentError::IssuanceFailed)
        );
    }
}

#[test]
fn missing_computers_keep_their_domain_error() {
    assert_eq!(
        issuance_error(AuthRpcError::Service {
            code: ErrorCode::NotFound,
            message: String::new(),
        }),
        AgentEnrollmentError::NotFound
    );
    assert_eq!(
        issuance_error(AuthRpcError::DeadlineExceeded),
        AgentEnrollmentError::IssuanceFailed
    );
}
