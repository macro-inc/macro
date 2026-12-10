use super::*;

#[test]
fn a_turn_keeps_the_first_kind_it_settled() {
    let mut kinds = TurnKinds::default();
    let session = AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let turn = macro_uuid::generate_uuid_v7();
    assert_eq!(
        kinds.settle(session, turn, CodeModeKind::Permissions),
        CodeModeKind::Permissions
    );
    assert_eq!(
        kinds.settle(session, turn, CodeModeKind::TypeScript),
        CodeModeKind::Permissions
    );
    let next = macro_uuid::generate_uuid_v7();
    assert_eq!(kinds.get(session, next), None);
    assert_eq!(
        kinds.settle(session, next, CodeModeKind::TypeScript),
        CodeModeKind::TypeScript
    );
}

#[test]
fn the_oldest_turn_is_forgotten_past_the_bound() {
    let mut kinds = TurnKinds::default();
    let session = AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let first = macro_uuid::generate_uuid_v7();
    kinds.settle(session, first, CodeModeKind::Permissions);
    for _ in 0..MAX_TURNS {
        kinds.settle(
            session,
            macro_uuid::generate_uuid_v7(),
            CodeModeKind::Permissions,
        );
    }
    assert_eq!(kinds.get(session, first), None);
    assert_eq!(kinds.kinds.len(), MAX_TURNS);
}

/// A long flag-on turn keeps its kind while 65 535 flag-off turns start
/// after it; only the next one past the bound forgets it.
#[test]
fn a_running_turn_outlasts_a_flood_of_flag_off_turns() {
    assert!(MAX_TURNS >= 65_536);
    let mut kinds = TurnKinds::default();
    let session = AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7());
    let running = macro_uuid::generate_uuid_v7();
    kinds.settle(session, running, CodeModeKind::Permissions);
    for _ in 1..MAX_TURNS {
        kinds.settle(
            AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7()),
            macro_uuid::generate_uuid_v7(),
            CodeModeKind::TypeScript,
        );
    }
    assert_eq!(kinds.get(session, running), Some(CodeModeKind::Permissions));
    kinds.settle(
        session,
        macro_uuid::generate_uuid_v7(),
        CodeModeKind::TypeScript,
    );
    assert_eq!(kinds.get(session, running), None);
}
