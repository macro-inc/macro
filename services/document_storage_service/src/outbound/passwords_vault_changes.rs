//! Publishes committed vault metadata changes to `macro.password_vault` as
//! id-only hints for live readers. Best effort: a failed publish is logged
//! and dropped, never failing the change, and readers re-read on resubscribe.
use macro_event_broker_core::MacroEventBroker;
use password_events::vault::{
    AgentAccessChangedMetadata, FoldersChangedMetadata, ItemsChangedMetadata, MAX_IDS_PER_EVENT,
    PasswordVaultMacroEvent, PasswordVaultTopicEvent,
};
use passwords_core::{models::VaultChange, ports::VaultChangeSink};
use tracing::Instrument;

/// Adapters are supplied by main, not constructed across crate boundaries.
pub struct KafkaVaultChanges<Broker> {
    pub broker: Broker,
}

impl<Broker: MacroEventBroker> KafkaVaultChanges<Broker> {
    fn events(change: VaultChange) -> Vec<PasswordVaultTopicEvent> {
        match change {
            VaultChange::Items { team, items } => items
                .chunks(MAX_IDS_PER_EVENT)
                .map(|chunk| {
                    PasswordVaultTopicEvent::ItemsChanged(ItemsChangedMetadata {
                        vault_id: team.0,
                        item_ids: chunk.iter().map(|item| item.0).collect(),
                    })
                })
                .collect(),
            VaultChange::Folders { team, folders } => folders
                .chunks(MAX_IDS_PER_EVENT)
                .map(|chunk| {
                    PasswordVaultTopicEvent::FoldersChanged(FoldersChangedMetadata {
                        vault_id: team.0,
                        folder_ids: chunk.to_vec(),
                    })
                })
                .collect(),
            VaultChange::AgentAccess {
                team,
                item,
                request,
            } => vec![PasswordVaultTopicEvent::AgentAccessChanged(
                AgentAccessChangedMetadata {
                    vault_id: team.0,
                    item_id: item.0,
                    request_id: request,
                },
            )],
        }
    }
}

impl<Broker: MacroEventBroker> VaultChangeSink for KafkaVaultChanges<Broker> {
    fn publish(&self, change: VaultChange) {
        for event in Self::events(change) {
            let span = tracing::info_span!(
                "passwords.vault_change.publish",
                vault_id = %event.vault_id(),
                outcome = tracing::field::Empty,
            );
            let _entered = span.enter();
            match self.broker.send_event(&PasswordVaultMacroEvent::new(event)) {
                Err(error) => {
                    span.record("outcome", "rejected");
                    tracing::warn!(error = ?error, "passwords vault change hint was not published");
                }
                Ok(sent) => {
                    drop(_entered);
                    tokio::spawn(
                        async move {
                            let outcome = match sent.await {
                                Ok(Ok(())) => "published",
                                _ => "failed",
                            };
                            tracing::Span::current().record("outcome", outcome);
                            if outcome == "failed" {
                                tracing::warn!("passwords vault change hint was not published");
                            }
                        }
                        .instrument(span),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod test;
