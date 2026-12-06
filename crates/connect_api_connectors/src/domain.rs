//! The API connectors' domain: what a user's Slack Home shows, and its store.

pub mod models;
pub mod ports;

pub use models::{HomeState, KEPT_CALLS, LinkedConnection, SHOWN_CALLS, ToolCall};
pub use ports::SlackHomeStore;
