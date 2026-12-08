//! Committed vault changes, published after commit as id-only refresh hints.
use super::*;

/// What changed in one team vault. Carries ids only: never names, URLs,
/// grants or values. A hint grants nothing; a reader re-reads the ids through
/// the service as itself, and an id it can no longer see is gone for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultChange {
    /// Items were created, changed, deleted, or their sharing changed.
    Items {
        /// The vault (its team).
        team: TeamId,
        /// Changed items.
        items: Vec<ItemId>,
    },
    /// Folders were created, renamed, moved or deleted.
    Folders {
        /// The vault (its team).
        team: TeamId,
        /// Changed folders.
        folders: Vec<Uuid>,
    },
    /// An agent's request for, or access to, one item changed.
    AgentAccess {
        /// The vault (its team).
        team: TeamId,
        /// The item.
        item: ItemId,
        /// The request, when the change concerns one.
        request: Option<Uuid>,
    },
}
impl VaultChange {
    /// One changed item.
    pub fn item(team: TeamId, item: ItemId) -> Self {
        Self::Items {
            team,
            items: vec![item],
        }
    }
    /// One changed folder.
    pub fn folder(team: TeamId, folder: Uuid) -> Self {
        Self::Folders {
            team,
            folders: vec![folder],
        }
    }
}
