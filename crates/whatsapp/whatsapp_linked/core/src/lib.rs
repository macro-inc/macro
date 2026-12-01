#![deny(missing_docs)]
//! Personal WhatsApp accounts linked as devices, the one `external_chat`
//! provider: pairing, the account's chat list, adding chats, inbound
//! ingestion and dispatching deliberate sends. DSS serves the `/whatsapp` API
//! and composes [`domain::provider::WhatsAppProvider`] into the external chat
//! service; the WhatsApp session service calls
//! [`domain::session::SessionService`] in-process. The two coordinate only
//! through Postgres rows and `NOTIFY`.

/// Session-service event and command types.
pub mod events;
/// WhatsApp JIDs.
pub mod jid;
/// Account, pairing, roster and chat list models shared with the web app.
pub mod models;

/// What a chat's people are called.
#[cfg(feature = "ports")]
pub mod people;
/// DSS use case: staged profile pictures become static files.
#[cfg(feature = "ports")]
pub mod pictures;
/// Port traits.
#[cfg(feature = "ports")]
pub mod ports;
/// WhatsApp as an external chat provider.
#[cfg(feature = "ports")]
pub mod provider;
/// DSS use cases: the account, pairing and chat list.
#[cfg(feature = "ports")]
pub mod service;
/// In-process API for the session service.
#[cfg(feature = "ports")]
pub mod session;

/// `NOTIFY` channels between DSS and the session service.
pub mod signals;
