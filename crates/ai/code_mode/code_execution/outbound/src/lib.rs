#![deny(missing_docs)]
//! The Deno runtime for code-mode programs, over a launcher that decides
//! where its process runs.
//!
//! [`deno::DenoEnvironment`] implements `code_execution_environment_core`'s
//! `ExecutionEnvironment`; [`deno::DirectLauncher`] runs Deno in this process
//! (local development and tests), the sandbox crate in bubblewrap.

pub mod deno;
