//! Chat, completions, and integration APIs hosted by the agent harness.

mod api;
pub mod config;
mod core;
mod in_process;
mod memory_schedule;
mod model;
mod server;
mod service;
mod teammate_owners;

pub use api::swagger::ApiDoc;
pub use server::{CognitionDeps, CognitionRuntime, build};
/// Bounded tool-free completions, which routine suggestions use too.
pub use service::structured_completion::{
    ToolFreeCompletion, ToolFreeCompletionService, ToolFreeRequest,
};
