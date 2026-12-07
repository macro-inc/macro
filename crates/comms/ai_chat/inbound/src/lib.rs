#![deny(missing_docs)]
//! Part of `ai_chat`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for the chat domain.

pub mod error_response;

#[cfg(feature = "attachment")]
pub mod attachment;

#[cfg(test)]
mod test;

pub mod http;

/// AI toolset exposing chat history to agents.
#[cfg(feature = "ai_tools")]
pub mod toolset;
