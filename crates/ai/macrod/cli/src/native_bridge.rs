//! Thin cross-platform I/O adapters bridging `macrod_core`'s pure domain and
//! `HarnessAdapter` logic to the local filesystem and terminal multiplexers.

pub(crate) mod steer;
pub(crate) mod tail;
pub(crate) mod transcript_fs;
