//! Macro Connect as a source of connections: the rows with `provider =
//! 'connect'`, served through `connect_client`. Connect owns the consent
//! flow, the grants and their refresh; Macro owns the OAuth apps.
//!
//! Connect's apps are addressed by the Pipedream slug they replace, or by
//! Connect's own id where they replace none. Its catalog is also the app
//! directory a user on Connect browses while the hosted one is down.

mod directory;
mod source;
mod vendor;

pub(crate) use directory::ConnectAppDirectory;
pub(crate) use source::ConnectSource;
pub use vendor::ConnectConfig;
pub(crate) use vendor::ConnectVendorClient;
