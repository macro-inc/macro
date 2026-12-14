//! Command line:
//! `mj [--name <key>] [--cpus <n>] [--mem <size>] [--io <n>] [--placement <any|local-only>] [--label k=v ...] -- <command...>`.

use std::ffi::OsString;
use std::num::NonZeroU16;

use clap::Parser;

use crate::core::key::Key;
use crate::core::label::Label;
use crate::core::resources::{self, ExpectedResources, MemorySize, Placement};

/// Runs a command exactly as given (same output, same exit code), records how
/// long it took and what it used, and sends that to the build telemetry
/// collector.
#[derive(Debug, Parser)]
#[command(name = "mj", version)]
pub struct Cli {
    /// Stable aggregation key, set by the recipe (e.g. `full-cargo-check`).
    /// Without it, mj derives one from the command, such as `cargo-test`.
    #[arg(long, value_parser = Key::parse)]
    pub name: Option<Key>,

    /// Expected CPU cores the command can use (positive integer).
    #[arg(long, value_name = "N")]
    pub cpus: Option<NonZeroU16>,

    /// Expected peak memory (binary units: K/Ki/KiB, M/Mi/MiB, G/Gi/GiB, T/Ti/TiB).
    #[arg(long = "mem", value_name = "SIZE")]
    pub mem: Option<MemorySize>,

    /// Expected I/O concurrency weight (0 to 16).
    #[arg(long, value_name = "N", value_parser = resources::parse_io)]
    pub io: Option<u8>,

    /// Where the command may run: `any` or `local-only` (defaults to `local-only`).
    #[arg(long, value_name = "PLACEMENT")]
    pub placement: Option<Placement>,

    /// Extra `key=value` attribute on the trace span; repeatable.
    #[arg(long = "label")]
    pub labels: Vec<Label>,

    /// The command to run, after `--`.
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<OsString>,
}

impl Cli {
    pub fn expected_resources(&self) -> ExpectedResources {
        ExpectedResources {
            cpus: self.cpus,
            memory: self.mem,
            io: self.io,
            placement: self.placement,
        }
    }
}

#[cfg(test)]
mod test;
