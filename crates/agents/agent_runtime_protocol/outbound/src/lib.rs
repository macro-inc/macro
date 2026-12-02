#![deny(missing_docs)]
//! Part of `agent_runtime_protocol`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Adapters implementing the domain wire port over physical transports.

/// Plain WebSocket carrier for logical protocol messages.
pub mod websocket;

/// Utilities for asserting direction-labelled JSON messages at the wire boundary.
#[cfg(any(test, feature = "test-utils"))]
pub mod testing;
