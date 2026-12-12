//! Deno-backed test doubles for hosts' tests.

/// Real Deno type checks; every run succeeds with `null`.
pub use code_execution_outbound::deno::testing::ChecksOnly;
