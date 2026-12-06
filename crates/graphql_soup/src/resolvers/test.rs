use super::*;

#[test]
fn a_delayed_session_update_cannot_mask_a_hard_deletion() {
    let session = EntityType::AgentSession.with_entity_string("session".to_owned());
    let other = EntityType::AgentSession.with_entity_string("other".to_owned());
    let mut received = vec![
        Patch::Updated(session.clone()),
        Patch::Deleted(session.clone()),
        Patch::Updated(other.clone()),
        Patch::Updated(session.clone()),
    ];

    assert_eq!(
        drain_soup_patches(&mut received, 4),
        [Patch::Deleted(session), Patch::Updated(other)]
    );
    assert!(received.is_empty());
}

#[test]
fn an_update_can_restore_a_previously_removed_call() {
    let call = EntityType::Call.with_entity_string("call".to_owned());
    let mut received = vec![Patch::Deleted(call.clone()), Patch::Updated(call.clone())];

    assert_eq!(drain_soup_patches(&mut received, 2), [Patch::Updated(call)]);
}
