//! The local telemetry settings shared by every tool that records local build
//! telemetry: the settings file (`~/.config/macro/local-telemetry.toml`) with its
//! endpoint and token, the opt-out switches (`MACRO_LOCAL_TELEMETRY`, `CI`,
//! `enabled = false`), the machine's name, and provisioning the token from
//! Doppler when the file doesn't exist yet (see [`provision`]).
//!
//! Sending is the caller's: `xtask_local_telemetry` buffers and sends events.

#![deny(missing_docs)]

mod config;
mod machine;
pub mod provision;

pub use config::{
    Config, ConfigError, DEFAULT_ENDPOINT, Paths, Provision, SWITCH_VAR, Setting, Switch, Token,
};
pub use machine::{MachineName, host_name};
