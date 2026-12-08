use super::*;

#[test]
fn pure_errors_retain_denial_codes_and_serialized_policy() {
    for (reason, code, serialized_reason) in [
        (
            DenyReason::AllowanceExhausted,
            "ai_allowance_exhausted",
            "allowance_exhausted",
        ),
        (
            DenyReason::FreeAllowanceExhausted,
            "ai_free_allowance_exhausted",
            "free_allowance_exhausted",
        ),
        (
            DenyReason::OverageLimitReached,
            "ai_overage_limit_reached",
            "overage_limit_reached",
        ),
        (
            DenyReason::OveragePaymentFailed,
            "ai_overage_payment_failed",
            "overage_payment_failed",
        ),
    ] {
        let error = AiAdmissionError::Denied(reason);
        assert_eq!(error.code(), code);
        assert!(!error.is_retryable());
        assert_eq!(
            serde_json::to_value(error).unwrap(),
            serde_json::json!({ "denied": serialized_reason }),
        );
    }
    let error = AiAdmissionError::Unavailable;
    assert_eq!(error.code(), "ai_billing_unavailable");
    assert!(error.is_retryable());
    assert_eq!(
        serde_json::to_value(error).unwrap(),
        serde_json::json!("unavailable"),
    );
}

#[tokio::test]
async fn pure_disabled_port_accepts_the_same_usage_feature() {
    let user = MacroUserIdStr::try_from("macro|admission@example.com".to_string()).unwrap();
    let admission: &dyn AiAdmissionService = &DisabledAiAdmissionService;
    let result: AdmissionFuture<'_> = admission.admit(&user, AiFeature::Chat);
    assert_eq!(result.await, Ok(()));
}
