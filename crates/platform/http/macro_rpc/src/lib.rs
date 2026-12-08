#![deny(missing_docs)]

//! What every Macro RPC service shares, so a new one writes only its proto,
//! its conversions and its service trait.
//!
//! A service is two layers. Its proto and the tonic + prost code generated
//! from it stay private to the service's crate. Over them, the crate's
//! hand-written SDK speaks only domain types: a service trait, an adapter
//! from the generated server trait to it, and a client with the same
//! operations. gRPC is the first transport, not the contract.
//!
//! This crate is the part that is the same for every service:
//!
//! - [`error`]: one error model. A domain error code travels as a gRPC code
//!   plus a `google.rpc.ErrorInfo` detail; a client gets it back as
//!   [`RpcError::Service`](error::RpcError::Service).
//! - [`deadline`]: the caller's deadline (`grpc-timeout`), enforced on both
//!   sides, for a whole stream as well as a unary call.
//! - [`convert`]: small helpers for proto ↔ domain conversions.
//! - [`server`]: mTLS, health, reflection, compression, limits, keepalive,
//!   and tracing, on an accept loop a `TaskTracker` tracks, ending
//!   caller-long streams when it drains.
//! - [`client`]: the mTLS channel (pinned, or CA-signed), deadlines, trace
//!   context, and retries of idempotent calls.
//! - [`telemetry`]: one `rpc.server` / `rpc.client` span per call.
//! - [`tls`]: mTLS under a private CA, for services inside Macro's network.

pub mod client;
pub mod convert;
pub mod deadline;
pub mod error;
pub mod server;
pub mod telemetry;
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod tls;

/// Encodings every server accepts and answers with, and every client
/// accepts. zstd first: it is what clients send; gzip is there for tools
/// such as `grpcurl`.
pub const COMPRESSION: [tonic::codec::CompressionEncoding; 2] = [
    tonic::codec::CompressionEncoding::Zstd,
    tonic::codec::CompressionEncoding::Gzip,
];
