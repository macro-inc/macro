//! The local telemetry settings shared by every tool that records local build
//! telemetry: the settings file (`~/.config/macro/local-telemetry.toml`) with its
//! endpoint and token, the opt-out switches (`MACRO_LOCAL_TELEMETRY`, `CI`,
//! `enabled = false`), the machine's name, and provisioning the token from
//! Doppler when the file doesn't exist yet (see [`provision`]).
//!
//! Sending is the caller's: `xtask_local_telemetry` buffers and sends events.

#![deny(missing_docs)]

use std::time::{SystemTime, UNIX_EPOCH};

mod config;
mod machine;
pub mod provision;
mod traceparent;

pub use config::{
    Config, ConfigError, DEFAULT_ENDPOINT, Paths, Provision, SWITCH_VAR, Setting, Switch, Token,
};
pub use machine::{MachineName, host_name};
pub use traceparent::{TRACEPARENT_ENV, TraceParent, parse_traceparent};

/// Whole nanoseconds since `UNIX_EPOCH`, saturated on overflow or pre-epoch
/// clocks.
pub fn unix_nanos(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

/// Whole seconds since `UNIX_EPOCH`, or `0` on pre-epoch clocks.
pub fn unix_seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}
