#![deny(missing_docs)]
//! Agent Runtime Protocol wire types.
//!
//! The Agent Runtime Protocol is the outer protocol used to communicate with
//! an agent runtime. It carries Agent Client Protocol (ACP) messages alongside
//! runtime control messages without interpreting the wrapped ACP payloads.
//!
//! Domain layer: protocol schema, role-oriented connections, and the physical transport port.

/// Caller-facing agent actions and their ACP translation.
pub mod action;
/// A typed duplex channel over the logical protocol stream.
#[cfg(feature = "transport")]
pub mod channel;
/// Role-oriented connections over a logical Agent Runtime Protocol stream.
#[cfg(feature = "transport")]
pub mod connection;
/// The log frame an agent leaves when it summarizes its own context.
pub mod context;
/// The Macro credential an external runtime's running agent holds.
pub mod credential;
/// The physical transport port.
pub mod ports;
/// The log frame a saved review leaves each time it changes.
pub mod review;
/// Versioned protocol message types.
pub mod schema;
/// The log frame an MCP tool call held for the owner's approval leaves.
pub mod tool_approval;

/// Agent-neutral reconstructed turn lifecycle.
pub mod turn;

/// Typed durable system events.
pub mod notification;
