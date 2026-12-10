#![deny(missing_docs)]
//! Session- and user-scoped code execution, SDK discovery, and durable tool-rendering records.
//!
//! Session and user code-mode use cases.

mod models;
mod ports;
mod service;

pub use models::*;
pub use ports::*;
pub use service::*;

mod documentation;
pub use documentation::*;

pub mod reviews;

mod activity;

mod user;
pub use user::*;

pub mod connected_apps;

pub mod teammate_apps;

pub mod ui_commands;

pub mod permissions;

mod gate;
pub use gate::*;

mod kinds;

pub mod permission_settings;
