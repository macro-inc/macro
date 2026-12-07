#![deny(missing_docs)]
//! Test doubles and suites for the connector service. Dev-only.
//!
//! - [`canary`], [`clock`], [`ids`]: canary secrets, a manual clock, seeded randomness.
//! - [`adapters`]: an in-memory adapter for every outbound port.
//! - [`contracts`]: one suite per outbound port, generic over the port, so the
//!   in-memory adapters and the production ones run the same checks.
//! - [`vendor`]: [`FakeVendor`], a strict simulated vendor behind `Transport`.
//! - [`browser`]: [`Browser`], which drives the hosted connect page against it.
//! - [`modes`]: one provider definition and vendor profile per auth mode.
//! - [`defs`]: reading definition files.
//! - [`world`]: [`Env`](world::Env), all of the above; the
//!   [`Implementation`](world::Implementation) factory that builds the
//!   service on it; [`World`], one implementation on one environment.
//! - [`suites`]: the service suites, generic over the implementation, and
//!   the macros that expand them into tests.

pub mod adapters;
pub mod browser;
pub mod canary;
pub mod clock;
pub mod contracts;
pub mod defs;
pub mod ids;
pub mod modes;
pub mod suites;
pub mod vendor;
pub mod world;

pub use browser::{Browser, BrowserError};
pub use canary::Canaries;
pub use clock::{ManualClock, T0};
pub use ids::SeededIds;
pub use modes::Mode;
pub use vendor::{Consent, Controls, FakeVendor, Profile};
pub use world::World;
