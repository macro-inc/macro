#![deny(missing_docs)]
//! Client for the connection gateway service.

pub mod client;

pub use client::{ConnectionGatewayClient, ConnectionGatewayTransport};
pub use connection_gateway_models as models;
