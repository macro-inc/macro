//! An in-memory adapter for every outbound port except `Transport`, whose
//! test adapter is [`crate::vendor::FakeVendor`]. Each passes its port's suite
//! in [`crate::contracts`].

pub mod clients;
pub mod connections;
pub mod lock;
pub mod recorders;
pub mod secrets;
pub mod sessions;
pub mod tokens;
pub mod vault;

pub use clients::MemClientRegistry;
pub use connections::MemConnectionRepo;
pub use lock::MemRefreshLock;
pub use recorders::{RecordingAudit, RecordingEvents};
pub use secrets::MemSecrets;
pub use sessions::MemSessionRepo;
pub use tokens::TestMacroTokens;
pub use vault::FakeVault;
