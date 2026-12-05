use super::*;
use crate::{AgentApprovalDanger, AgentApprovalScreenshot};
use macro_event_broker_core::access::{Access, Audience, EntityRef, PublicEntityType, Stage};
use macro_user_id::user_id::MacroUserIdStr;

const AGENT: &str = "macro|agent@example.com";

fn agent() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(AGENT.to_owned()).unwrap()
}

fn requested() -> AgentApprovalTopicEvent {
    AgentApprovalTopicEvent::Requested(AgentApprovalRequestedMetadata {
        agent_user_id: agent(),
        team_id: Uuid::from_u128(1),
        request_id: Uuid::from_u128(3),
        channel_id: Uuid::from_u128(4),
        danger: AgentApprovalDanger::Payment,
        purpose: "Pay the invoice?".to_owned(),
        screenshot: Some(AgentApprovalScreenshot {
            file_id: "file-1".to_owned(),
            width: 1280,
            height: 800,
        }),
        expires_at: "2026-12-04T12:00:00Z".parse().unwrap(),
        addressed_to: vec![MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap()],
    })
}

fn answered() -> AgentApprovalTopicEvent {
    AgentApprovalTopicEvent::Answered(AgentApprovalAnsweredMetadata {
        recipient_user_id: agent(),
        team_id: Uuid::from_u128(1),
        request_id: Uuid::from_u128(3),
        status: AgentApprovalOutcome::Approved,
    })
}

/// A request is announced to the asking agent alone, never to the people
/// asked, as a stable event about the request.
#[test]
fn a_request_is_for_its_agent_alone() {
    let event = requested();
    let Access::Public(public) = event.access().unwrap() else {
        panic!("a request is public");
    };

    assert_eq!(public.name, "agent_approvals.request.created");
    assert_eq!(
        public.entity,
        EntityRef::new(
            PublicEntityType::AgentApprovalRequest,
            "00000000-0000-0000-0000-000000000003"
        )
    );
    assert_eq!(public.audience, Audience::Recipient { user_id: agent() });
    assert_eq!(public.stage, Stage::Stable);
    assert_eq!(
        serde_json::to_value(public.payload.as_ref()).unwrap(),
        serde_json::json!({
            "event_type": "agent_approvals.request.created",
            "metadata": {
                "agentUserId": "macro|agent@example.com",
                "teamId": "00000000-0000-0000-0000-000000000001",
                "requestId": "00000000-0000-0000-0000-000000000003",
                "channelId": "00000000-0000-0000-0000-000000000004",
                "danger": "payment",
                "purpose": "Pay the invoice?",
                "screenshot": {"fileId": "file-1", "width": 1280, "height": 800},
                "expiresAt": "2026-12-04T12:00:00Z",
                "addressedTo": ["macro|owner@example.com"],
            },
        })
    );
}

/// An answer wakes the asking agent alone, and its delivered body drops the
/// routing recipient.
#[test]
fn an_answer_is_for_its_agent_alone_without_the_recipient() {
    let event = answered();
    let Access::Public(public) = event.access().unwrap() else {
        panic!("an answer is public");
    };

    assert_eq!(public.name, "agent_approvals.request.answered");
    assert_eq!(
        public.entity,
        EntityRef::new(
            PublicEntityType::AgentApprovalRequest,
            "00000000-0000-0000-0000-000000000003"
        )
    );
    assert_eq!(public.audience, Audience::Recipient { user_id: agent() });
    assert_eq!(public.stage, Stage::Stable);
    assert_eq!(
        serde_json::to_value(public.payload.as_ref()).unwrap(),
        serde_json::json!({
            "event_type": "agent_approvals.request.answered",
            "metadata": {
                "teamId": "00000000-0000-0000-0000-000000000001",
                "requestId": "00000000-0000-0000-0000-000000000003",
                "status": "approved",
            },
        })
    );
}
