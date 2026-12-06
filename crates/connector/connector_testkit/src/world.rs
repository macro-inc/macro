//! A `ConnectorService` on in-memory adapters, a `FakeVendor` and a manual clock.

use std::sync::Arc;

use connector_core::service::{ConnectorService, ServiceConfig};

use crate::adapters::{
    FakeVault, MemClientRegistry, MemConnectionRepo, MemRefreshLock, MemSecrets, MemSessionRepo,
    RecordingAudit, RecordingEvents, TestUserTokens,
};
use crate::canary::Canaries;
use crate::clock::ManualClock;
use crate::ids::SeededIds;
use crate::modes::Mode;
use crate::vendor::FakeVendor;

/// Production's public origin.
pub const PROD_ORIGIN: &str = "https://connect.macro.com";
/// Dev's public origin.
pub const DEV_ORIGIN: &str = "https://connect.dev.macro.com";
/// Dev's legacy alias, still the callback some vendors hold.
pub const LEGACY_DEV_ORIGIN: &str = "https://connect-dev.macro.com";

/// Everything a service test needs, seeded: the service and every adapter
/// behind it, kept for inspection.
pub struct World {
    /// The seed everything random came from.
    pub seed: u64,
    /// The service's settings.
    pub config: ServiceConfig,
    /// Time.
    pub clock: Arc<ManualClock>,
    /// Randomness.
    pub ids: Arc<SeededIds>,
    /// Every fake secret.
    pub canaries: Canaries,
    /// Every vendor.
    pub vendor: FakeVendor,
    /// Connection rows.
    pub connections: Arc<MemConnectionRepo>,
    /// Connect sessions.
    pub sessions: Arc<MemSessionRepo>,
    /// The vault.
    pub vault: Arc<FakeVault>,
    /// Provider secrets.
    pub secrets: Arc<MemSecrets>,
    /// MCP client registrations.
    pub clients: Arc<MemClientRegistry>,
    /// The refresh lock.
    pub refresh_lock: Arc<MemRefreshLock>,
    /// Events sent to Macro.
    pub events: Arc<RecordingEvents>,
    /// Audit entries.
    pub audit: Arc<RecordingAudit>,
    /// Macro user tokens (for edge-shaped tests).
    pub tokens: Arc<TestUserTokens>,
    /// The service under test.
    pub service: Arc<ConnectorService>,
}

impl World {
    /// A world on `origin` at `T0`, seeded with `seed`, with `modes`
    /// installed: definitions in the catalog, profiles in the vendor,
    /// provider secrets in `secrets`.
    pub fn new(seed: u64, origin: &str, modes: Vec<Mode>) -> World {
        let _ = (seed, origin, modes);
        todo!("World::new")
    }
}
