use super::*;
use macro_event_broker_core::NoopMacroEventBroker;
use passwords_core::models::{ItemId, TeamId};
use uuid::Uuid;

#[test]
fn a_large_change_splits_into_bounded_id_only_events() {
    let items: Vec<_> = (0..1001).map(|id| ItemId(Uuid::from_u128(id))).collect();
    let events = KafkaVaultChanges::<NoopMacroEventBroker>::events(VaultChange::Items {
        team: TeamId(Uuid::from_u128(7)),
        items,
    });

    let sizes: Vec<_> = events
        .iter()
        .map(|event| match event {
            PasswordVaultTopicEvent::ItemsChanged(metadata) => {
                assert_eq!(metadata.vault_id, Uuid::from_u128(7));
                metadata.item_ids.len()
            }
            other => panic!("unexpected event {other:?}"),
        })
        .collect();
    assert_eq!(sizes, vec![500, 500, 1]);
}
