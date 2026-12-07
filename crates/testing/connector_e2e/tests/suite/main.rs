//! The connector service's whole-stack suite: everything through the
//! `connector_inbound` routers (`oneshot`) over the real core, on the
//! Postgres adapters against a real Postgres (`#[sqlx::test]` gives each
//! test its own database with `connector_outbound`'s migrations), with the
//! testkit's `FakeVendor` as the only way out.
//!
//! - `journey`: every auth mode, begin to disconnect.
//! - `edges`: the private API's refusals and the proxy's promises.
//! - `concurrency`: one refresh for many racing calls, through the
//!   Postgres advisory lock and version swap.
//! - `housekeeping`: `refresh_due` and `expire_sessions` on real rows.
//! - `leaks`: the scans themselves see the database.

mod concurrency;
mod edges;
mod housekeeping;
mod journey;
mod leaks;

use connector_core::model::MacroUserId;
use connector_testkit::World;

/// The seed a test uses unless it sweeps several.
const SEED: u64 = 7;

/// The Macro user most tests act for.
fn ada() -> MacroUserId {
    World::user("ada")
}

/// Another Macro user.
fn eve() -> MacroUserId {
    World::user("eve")
}
