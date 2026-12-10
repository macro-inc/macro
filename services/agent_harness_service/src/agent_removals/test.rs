use super::*;

#[test]
fn only_the_computer_busy_code_becomes_a_retryable_removal_refusal() {
    for (code, expected) in [
        (ErrorCode::ComputerBusy, "computer_busy"),
        (ErrorCode::Conflict, "internal"),
        (ErrorCode::NotFound, "not_found"),
    ] {
        let refusal = refusal(AuthRpcError::Service {
            code,
            message: String::new(),
        });
        assert_eq!(<&str>::from(&refusal), expected);
    }

    assert!(matches!(
        refusal(AuthRpcError::DeadlineExceeded),
        TeamAgentError::Internal(_)
    ));
}
