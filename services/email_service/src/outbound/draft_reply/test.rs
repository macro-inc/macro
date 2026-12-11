use super::*;

#[test]
fn the_harness_answer_maps_to_the_domain_outcome() {
    let written = read_answer(
        StatusCode::OK,
        Some(br#"{"text":"Sounds good.","model":"google/gemini-4-hydrogen","billable":false}"#),
    )
    .unwrap();
    assert_eq!(written.text, "Sounds good.");
    assert_eq!(written.model, "google/gemini-4-hydrogen");

    let limited = read_answer(
        StatusCode::PAYMENT_REQUIRED,
        Some(br#"{"error":"AI usage limit reached.","code":"ai_allowance_exhausted"}"#),
    );
    assert!(matches!(
        limited,
        Err(ReplyWriteError::UsageLimit { code, .. }) if code == "ai_allowance_exhausted"
    ));
    assert!(matches!(
        read_answer(StatusCode::UNPROCESSABLE_ENTITY, Some(b"{}")),
        Err(ReplyWriteError::Refused)
    ));
    assert!(matches!(
        read_answer(StatusCode::SERVICE_UNAVAILABLE, None),
        Err(ReplyWriteError::BillingUnavailable)
    ));
    assert!(matches!(
        read_answer(StatusCode::GATEWAY_TIMEOUT, None),
        Err(ReplyWriteError::Timeout)
    ));
    assert!(matches!(
        read_answer(StatusCode::BAD_GATEWAY, None),
        Err(ReplyWriteError::Upstream(_))
    ));
    assert!(matches!(
        read_answer(StatusCode::INTERNAL_SERVER_ERROR, None),
        Err(ReplyWriteError::Failed(_))
    ));
}

#[tokio::test]
async fn draft_reply_is_off_when_posthog_cannot_answer() {
    let user = MacroUserIdStr::parse_from_str("macro|ada@example.com").unwrap();
    let unreachable = feature_flags_outbound::FeatureFlagsClient::from_reader(
        feature_flags_outbound::Reader::PostHog(
            feature_flags_outbound::posthog::PostHogFeatureFlags::new(
                "http://127.0.0.1:9",
                "placeholder".to_owned(),
                std::time::Duration::from_secs(3),
                macro_env::Environment::Local,
            )
            .unwrap(),
        ),
        macro_env::Environment::Local,
    );

    assert!(!FlagDraftReplyRollout::new(unreachable).enabled(&user).await);
}

#[test]
fn draft_guidance_accepts_old_and_empty_requests_and_crosses_the_harness_boundary() {
    use email_core::draft_reply::{DraftReplyInput, DraftReplyTrigger};
    let old: DraftReplyInput = serde_json::from_str("{}").unwrap();
    assert!(old.instruction.is_none());
    assert!(old.current_draft.is_none());
    let empty: DraftReplyInput = serde_json::from_str(r#"{"instruction":""}"#).unwrap();
    assert_eq!(empty.instruction.as_deref(), Some(""));
    assert!(empty.validate().is_ok());
    let input: DraftReplyInput =
        serde_json::from_str(r#"{"instruction":"Shorter","current_draft":"Current edits"}"#)
            .unwrap();
    let body = WriteReplyBody {
        thread_id: uuid::Uuid::nil(),
        subject: None,
        messages: &[],
        model: None,
        trigger: DraftReplyTrigger::Click,
        input: &input,
    };
    let json = serde_json::to_value(body).unwrap();
    assert_eq!(json["instruction"], "Shorter");
    assert_eq!(json["current_draft"], "Current edits");
}
