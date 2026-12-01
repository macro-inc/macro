//! Driving adapters: the REST API over mTLS, the same API over gRPC, the
//! REST health route, the periodic upkeep, and the operator CLI.

pub mod axum_router;
pub mod cli;
pub mod grpc;
pub mod health;
pub mod moves;
pub mod swagger;
pub mod tls;
pub mod upkeep;
