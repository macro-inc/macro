use super::*;
use macro_user_id::cowlike::CowLike;

#[test]
fn resolution_is_keyed_by_recipient_and_keeps_its_outbox_id() {
    let recipient = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let outbox_id = Uuid::from_u128(7);
    let event = PasswordMacroEvent::access_request_resolved(
        outbox_id,
        AccessRequestResolvedMetadata {
            recipient_user_id: recipient,
            team_id: Uuid::from_u128(1),
            item_id: Uuid::from_u128(2),
            request_id: Uuid::from_u128(3),
            status: AccessRequestResolution::Approved,
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    assert_eq!(event.event().event_id, outbox_id);
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["event_type"], "passwords.access_request.resolved");
    assert_eq!(
        json["metadata"],
        serde_json::json!({
            "recipientUserId": "macro|agent@example.com",
            "teamId": "00000000-0000-0000-0000-000000000001",
            "itemId": "00000000-0000-0000-0000-000000000002",
            "requestId": "00000000-0000-0000-0000-000000000003",
            "status": "approved",
        })
    );
}

#[test]
fn a_credential_hint_is_keyed_by_recipient_and_keeps_its_outbox_id() {
    let recipient = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let outbox_id = Uuid::from_u128(9);
    let event = PasswordMacroEvent::credential_changed(
        outbox_id,
        CredentialChangedMetadata {
            recipient_user_id: recipient,
            team_id: Uuid::from_u128(1),
            item_id: Uuid::from_u128(2),
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    assert_eq!(event.event().event_id, outbox_id);
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["event_type"], "passwords.credential.changed");
    assert_eq!(
        json["metadata"],
        serde_json::json!({
            "recipientUserId": "macro|agent@example.com",
            "teamId": "00000000-0000-0000-0000-000000000001",
            "itemId": "00000000-0000-0000-0000-000000000002",
        })
    );
}

#[test]
fn a_credential_request_is_keyed_by_its_agent_and_carries_no_value() {
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let owner = MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned();
    let event = PasswordMacroEvent::credential_requested(
        Uuid::from_u128(9),
        CredentialRequestedMetadata {
            agent_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            channel_id: Uuid::from_u128(4),
            need: CredentialNeed::ApiKey,
            host: Some("api.example.com".to_owned()),
            purpose: "Pull last month's invoices".to_owned(),
            expires_at: "2026-12-04T12:00:00Z".parse().unwrap(),
            addressed_to: vec![owner],
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    assert_eq!(event.event().event_id, Uuid::from_u128(9));
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["event_type"], "passwords.credential_request.created");
    assert_eq!(
        json["metadata"],
        serde_json::json!({
            "agentUserId": "macro|agent@example.com",
            "teamId": "00000000-0000-0000-0000-000000000001",
            "requestId": "00000000-0000-0000-0000-000000000003",
            "channelId": "00000000-0000-0000-0000-000000000004",
            "need": "api_key",
            "host": "api.example.com",
            "purpose": "Pull last month's invoices",
            "expiresAt": "2026-12-04T12:00:00Z",
            "addressedTo": ["macro|owner@example.com"],
        })
    );
}

#[test]
fn an_answer_hint_is_keyed_by_its_agent() {
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let event = PasswordMacroEvent::credential_request_answered(
        Uuid::from_u128(10),
        CredentialRequestAnsweredMetadata {
            recipient_user_id: agent,
            team_id: Uuid::from_u128(1),
            request_id: Uuid::from_u128(3),
            status: CredentialRequestOutcome::PendingReview,
            item_id: Some(Uuid::from_u128(2)),
        },
    );

    assert_eq!(event.key(), "macro|agent@example.com");
    let json = serde_json::to_value(&event.event().event).unwrap();
    assert_eq!(json["event_type"], "passwords.credential_request.answered");
    assert_eq!(json["metadata"]["status"], "pending_review");
    assert_eq!(
        json["metadata"]["itemId"],
        "00000000-0000-0000-0000-000000000002"
    );
}

#[test]
fn a_vault_hint_is_keyed_by_vault_and_carries_only_ids() {
    let event = vault::PasswordVaultMacroEvent::new(vault::PasswordVaultTopicEvent::ItemsChanged(
        vault::ItemsChangedMetadata {
            vault_id: Uuid::from_u128(1),
            item_ids: vec![Uuid::from_u128(2)],
        },
    ));

    assert_eq!(event.key(), "00000000-0000-0000-0000-000000000001");
    assert_eq!(
        serde_json::to_value(&event.event().event).unwrap(),
        serde_json::json!({
            "event_type": "password_vault.items.changed",
            "metadata": {
                "vaultId": "00000000-0000-0000-0000-000000000001",
                "itemIds": ["00000000-0000-0000-0000-000000000002"],
            },
        })
    );
}
