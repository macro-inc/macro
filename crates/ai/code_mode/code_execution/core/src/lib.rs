#![deny(missing_docs)]
//! Bounded JavaScript execution: admission and cancellation policy, the
//! protocol vocabulary, and the ports a runner implements.
//!
//! Attended programs are type-checked before running. The Deno runner and
//! checker adapters live in `code_execution_outbound`.

mod context;
mod models;
mod operations;
mod ports;
mod service;

pub use models::*;
pub use operations::{
    Operation, RootExport, operations, sdk_declaration_files, sdk_declarations, sdk_fingerprint,
    sdk_members, sdk_root_export, sdk_string_literals,
};
pub use ports::*;
pub use service::*;
