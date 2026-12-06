use super::*;
use macro_user_id::cowlike::CowLike;

#[test]
fn a_request_is_keyed_by_its_agent_and_keeps_its_outbox_id() {
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let event = AgentApprovalMacroEvent::requested(
        Uuid::from_u128(9),
        AgentApprovalRequestedMetadata {
            agent_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            channel_id: Uuid::from_u128(4),
            danger: AgentApprovalDanger::SendMoney,
            purpose: "Pay the invoice?".to_owned(),
            screenshot: Some(AgentApprovalScreenshot {
                file_id: "file-1".to_owned(),
                width: 1280,
                height: 800,
            }),
            expires_at: "2026-12-04T12:00:00Z".parse().unwrap(),
            addressed_to: vec![owner],
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    assert_eq!(event.event().event_id, Uuid::from_u128(9));
    assert_eq!(
        serde_json::to_value(&event.event().event).unwrap(),
        serde_json::json!({
            "event_type": "agent_approvals.request.created",
            "metadata": {
                "agentUserId": "macro|agent@example.com",
                "teamId": "00000000-0000-0000-0000-000000000001",
                "requestId": "00000000-0000-0000-0000-000000000003",
                "channelId": "00000000-0000-0000-0000-000000000004",
                "danger": "send_money",
                "purpose": "Pay the invoice?",
                "screenshot": {"fileId": "file-1", "width": 1280, "height": 800},
                "expiresAt": "2026-12-04T12:00:00Z",
                "addressedTo": ["macro|owner@example.com"],
            },
        })
    );
}

#[test]
fn an_answer_is_keyed_by_its_agent() {
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let event = AgentApprovalMacroEvent::answered(
        Uuid::from_u128(10),
        AgentApprovalAnsweredMetadata {
            recipient_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            status: AgentApprovalOutcome::Declined,
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["event_type"], "agent_approvals.request.answered");
    assert_eq!(json["metadata"]["status"], "declined");
}

#[test]
fn every_danger_round_trips_through_its_stored_text() {
    for danger in [
        AgentApprovalDanger::Payment,
        AgentApprovalDanger::SendMoney,
        AgentApprovalDanger::DeleteData,
        AgentApprovalDanger::IrreversibleSubmit,
        AgentApprovalDanger::ShareSecret,
        AgentApprovalDanger::PostPublicly,
        AgentApprovalDanger::AcceptTerms,
        AgentApprovalDanger::ContactOutsider,
    ] {
        assert_eq!(AgentApprovalDanger::parse(danger.as_str()), Some(danger));
        assert_eq!(
            serde_json::to_value(danger).unwrap(),
            serde_json::json!(danger.as_str())
        );
    }
}
