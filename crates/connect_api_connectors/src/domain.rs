//! The API connectors' domain: each vendor's tools, the ports they call
//! vendors through, and what a user's Slack Home shows.

pub(crate) mod autodesk;
pub(crate) mod connector;
pub(crate) mod google_drive;
pub(crate) mod google_forms;
pub(crate) mod google_meet;
pub(crate) mod google_tasks;
pub(crate) mod highlevel;
pub mod models;
pub mod ports;
pub mod service;
pub(crate) mod slack;
pub mod slack_home;
pub(crate) mod youtube;

pub(crate) use models::ToolError;
pub use models::{HomeState, KEPT_CALLS, LinkedConnection, SHOWN_CALLS, ToolCall};
pub use ports::{SlackHomeStore, VendorApis};
