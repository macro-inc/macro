//! Command line: `mj [--name <key>] [--label k=v ...] -- <command...>`.

use std::ffi::OsString;

use clap::Parser;

use crate::core::key::Key;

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
    #[arg(long = "label", value_parser = parse_label)]
    pub labels: Vec<(String, String)>,

    /// The command to run, after `--`.
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<OsString>,
}

const MAX_LABEL_KEY_LEN: usize = 32;
const MAX_LABEL_VALUE_LEN: usize = 256;

fn parse_label(text: &str) -> Result<(String, String), String> {
    let Some((key, value)) = text.split_once('=') else {
        return Err(format!("label `{text}` is not key=value"));
    };

    let key_is_valid = !key.is_empty()
        && key.len() <= MAX_LABEL_KEY_LEN
        && key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if !key_is_valid {
        return Err(format!(
            "label key `{key}` must be 1-{MAX_LABEL_KEY_LEN} lowercase letters, digits or `_`"
        ));
    }
    if value.len() > MAX_LABEL_VALUE_LEN {
        return Err(format!(
            "label `{key}` value is longer than {MAX_LABEL_VALUE_LEN} bytes"
        ));
    }

    Ok((key.to_string(), value.to_string()))
}

#[cfg(test)]
mod test;
