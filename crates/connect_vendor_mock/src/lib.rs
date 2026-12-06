#![deny(missing_docs)]

//! Mock vendors for Connect's tests: one stateful OAuth server and MCP or API
//! endpoint per live app, imitating that vendor's observed behaviour.
//!
//! Each live app has a profile in `crates/connect_vendor_mock/profiles/<app>.toml`. Every
//! value in it comes from the vendor's own docs (a URL in `sources`) or from
//! a recorded real response in `crates/connect_vendor_mock/observations/<app>/`; nothing is
//! invented. [`MockVendor`] serves one profile on a local port, with the
//! vendor's limits (token expiry, refresh rotation, rate limits, scope and
//! error quirks) and fault switches for tests.

pub mod fleet;
pub mod manifest;
mod observation;
pub mod profile;
mod server;

pub use fleet::MockFleet;
pub use manifest::Manifest;
pub use profile::{Profile, ProfileError, load_profile, load_profiles, profiles_dir};
pub use server::{Fault, MockVendor, Recorded};
