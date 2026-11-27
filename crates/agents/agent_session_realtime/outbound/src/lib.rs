#![deny(missing_docs)]
//! Part of `agent_session_realtime`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Transport adapters feeding the fan-out.

/// Runs of frames over a Redis Stream: the harness' publisher and the
/// consumer-group reader.
pub mod redis_stream;
