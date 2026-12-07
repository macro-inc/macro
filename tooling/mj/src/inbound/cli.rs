//! Command line: `mj [--name <key>] [--label k=v ...] -- <command...>`.

use std::ffi::OsString;

use clap::Parser;

use crate::core::key::Key;
use crate::core::label::Label;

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

    /// Extra `key=value` attribute on the trace span; repeatable.
    #[arg(long = "label")]
    pub labels: Vec<Label>,

    /// The command to run, after `--`.
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<OsString>,
}

#[cfg(test)]
mod test;
