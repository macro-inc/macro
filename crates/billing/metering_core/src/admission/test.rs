use ai_billing_core::{AiAdmissionError, DenyReason};

use super::*;

fn order(checks: &[Check]) -> CheckOrder {
    CheckOrder::new(checks.to_vec()).unwrap()
}

#[test]
fn an_order_names_each_check_once() {
    assert_eq!(
        CheckOrder::new(vec![
            Check::Authenticated,
            Check::Allowance,
            Check::Authenticated
        ]),
        Err(RepeatedCheck(Check::Authenticated))
    );
}

#[test]
fn checks_follow_the_gateways_order() {
    let order = order(&[Check::Authenticated, Check::ModelAllowed, Check::Allowance]);
    assert_eq!(order.after(None), Some(Check::Authenticated));
    assert_eq!(
        order.after(Some(Check::Authenticated)),
        Some(Check::ModelAllowed)
    );
    assert_eq!(
        order.after(Some(Check::ModelAllowed)),
        Some(Check::Allowance)
    );
    assert_eq!(order.after(Some(Check::Allowance)), None);
    assert_eq!(order.after(Some(Check::RunSlot)), None);
}

#[test]
fn a_passing_answer_moves_on_and_the_last_admits() {
    let order = order(&[Check::RolloutEnabled, Check::Allowance]);
    assert_eq!(
        admit(&order, &CheckAnswer::RolloutEnabled(true)),
        Admission::Next(Check::Allowance)
    );
    assert_eq!(
        admit(&order, &CheckAnswer::Allowance(Ok(()))),
        Admission::Admitted
    );
}

/// Every failing answer, and the typed refusal it gives.
#[test]
fn each_failing_answer_refuses_with_its_reason() {
    let order = order(&[]);
    let model = RequestedModel::new("claude-3-opus").unwrap();
    for (answer, refusal) in [
        (
            CheckAnswer::Authenticated(Err(AuthFailure::Unknown)),
            Refusal::Unauthenticated(AuthFailure::Unknown),
        ),
        (
            CheckAnswer::NotHeld(Some(10)),
            Refusal::Held { retry_after: 10 },
        ),
        (
            CheckAnswer::RolloutEnabled(false),
            Refusal::AgentTeammatesOff,
        ),
        (CheckAnswer::OwnerIsUser(false), Refusal::OwnerNotUser),
        (
            CheckAnswer::OnComputer(Placement::LookupFailed),
            Refusal::NotOnComputer(Placement::LookupFailed),
        ),
        (CheckAnswer::WakeHeader(false), Refusal::BadWakeHeader),
        (
            CheckAnswer::ModelAllowed(Err(model.clone())),
            Refusal::ModelNotAllowed(model),
        ),
        (
            CheckAnswer::RequestPolicy(Err("stored state is refused")),
            Refusal::InvalidRequest("stored state is refused"),
        ),
        (
            CheckAnswer::UpstreamConfigured(false),
            Refusal::NotConfigured,
        ),
        (
            CheckAnswer::Allowance(Err(AiAdmissionError::Unavailable)),
            Refusal::Billing(AiAdmissionError::Unavailable),
        ),
        (CheckAnswer::RunSlot(false), Refusal::RunSlotExhausted),
    ] {
        assert_eq!(admit(&order, &answer), Admission::Refused(refusal));
    }
}

/// A billing refusal keeps billing's code end to end, so a wire dialect can
/// send it and a span always records it.
#[test]
fn a_billing_refusal_keeps_its_code() {
    let refusal = Refusal::Billing(AiAdmissionError::Denied(DenyReason::AllowanceExhausted));
    assert_eq!(refusal.tag(), "billing");
    assert_eq!(refusal.billing_code(), Some("ai_allowance_exhausted"));
    assert_eq!(Refusal::AgentTeammatesOff.billing_code(), None);
}

#[test]
fn a_requested_model_is_bounded() {
    assert_eq!(RequestedModel::new(""), None);
    assert_eq!(
        RequestedModel::new(&"m".repeat(RequestedModel::MAX_LEN + 1)),
        None
    );
    assert_eq!(
        RequestedModel::new("gpt-6-luna").map(|model| model.as_str().to_owned()),
        Some("gpt-6-luna".to_owned())
    );
}
