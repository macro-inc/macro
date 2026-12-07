//! The connector service's events: what changed at the service, applied to
//! Macro's index of a user's hosted connections.
//!
//! The service posts an event when a connection is made, changes status or
//! goes; the events route checks its signature and hands it here. Each
//! event applies once, whatever the number of deliveries.

use crate::models::ConnectorKey;
use macro_user_id::user_id::MacroUserIdStr;

/// One event from the connector service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceEvent {
    /// A connection was made, or made again.
    Connected {
        /// Whose connection it is.
        user: MacroUserIdStr<'static>,
        /// The service's id for it.
        connection_id: String,
        /// The service's provider it is to.
        provider_id: String,
        /// The account's label: an email, a workspace.
        account_label: String,
        /// Whether its grant works.
        working: bool,
    },
    /// A connection's grant started or stopped working.
    StatusChanged {
        /// Whose connection it is.
        user: MacroUserIdStr<'static>,
        /// The service's id for it.
        connection_id: String,
        /// Whether its grant works now.
        working: bool,
    },
    /// A connection was removed at the service.
    Disconnected {
        /// Whose connection it was.
        user: MacroUserIdStr<'static>,
        /// The service's id for it.
        connection_id: String,
    },
}

/// What applying an event did, for the host's hooks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventEffect {
    /// The user's connection to `key` was made.
    Connected {
        /// Whose connection it is.
        user: MacroUserIdStr<'static>,
        /// The app.
        key: ConnectorKey,
    },
    /// The user's last connection to `key` went.
    Removed {
        /// Whose connection it was.
        user: MacroUserIdStr<'static>,
        /// The app.
        key: ConnectorKey,
    },
    /// Applied, with nothing for the hooks: a status change, a second
    /// account removed while another remains, or an event about a
    /// connection Macro doesn't know.
    Quiet,
    /// This event was applied before; nothing changed.
    Repeated,
}

/// Applying the connector service's events.
///
/// `#[async_trait]` because the events route holds it as
/// `Arc<dyn ServiceEvents>`, whatever stores the index.
#[async_trait::async_trait]
pub trait ServiceEvents: Send + Sync {
    /// Apply `event`, delivered as `event_id`, once.
    async fn apply(
        &self,
        event_id: &str,
        event: ServiceEvent,
    ) -> Result<EventEffect, rootcause::Report>;
}
