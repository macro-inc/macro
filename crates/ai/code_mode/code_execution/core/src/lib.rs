#![deny(missing_docs)]
//! Bounded JavaScript execution: admission and cancellation policy, the
//! protocol vocabulary, and the SDK endpoints a program reaches.
//!
//! Attended programs are type-checked before running. Where programs run is
//! a `code_execution_environment_core::ExecutionEnvironment`: the in-process Deno
//! runtime in `code_execution_outbound`, or the remote sandbox service.

mod context;
mod endpoints;
mod models;
mod operations;
mod ports;
mod service;

pub use endpoints::{SdkHost, sdk_endpoints};
pub use models::*;
pub use operations::{
    Operation, RootExport, operations, sdk_declaration_files, sdk_declarations, sdk_fingerprint,
    sdk_members, sdk_root_export, sdk_string_literals,
};
pub use ports::*;
pub use service::*;
