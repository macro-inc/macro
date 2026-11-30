use super::*;

#[test]
fn kinds_use_their_event_types_on_the_wire() {
    for (kind, event_type) in [
        (
            AgentSessionNotificationKind::TurnEnded,
            "agent_session_settled",
        ),
        (
            AgentSessionNotificationKind::WaitingForInput,
            "agent_session_waiting_for_input",
        ),
        (AgentSessionNotificationKind::Ping, "ping"),
    ] {
        assert_eq!(<&'static str>::from(kind), event_type);
        assert_eq!(event_type.parse::<AgentSessionNotificationKind>(), Ok(kind));
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            serde_json::json!(event_type)
        );
    }
    assert!(
        "agent_session_mentioned"
            .parse::<AgentSessionNotificationKind>()
            .is_err()
    );
}

#[test]
fn an_untouched_session_notifies_for_every_kind() {
    let settings = AgentSessionNotificationSettings::default();

    assert!(AgentSessionNotificationKind::iter().all(|kind| settings.allows(kind)));
    assert!(settings.disabled().is_empty());
}

#[test]
fn disabled_kinds_round_trip() {
    let off = BTreeSet::from([AgentSessionNotificationKind::TurnEnded]);
    let settings = AgentSessionNotificationSettings::with_disabled(&off);

    assert!(!settings.allows(AgentSessionNotificationKind::TurnEnded));
    assert!(settings.allows(AgentSessionNotificationKind::WaitingForInput));
    assert!(settings.allows(AgentSessionNotificationKind::Ping));
    assert_eq!(settings.disabled(), off);
}
