//! The aggregation key and the other bounded values that become metric labels.
//!
//! Metric labels must stay low-cardinality, so everything here is either
//! chosen by a recipe (`--name`) or squeezed into a short, fixed character set.
//! Free text (the full command line) only ever goes on the trace span.

use std::ffi::OsString;
use std::fmt;
use std::path::Path;

const MAX_KEY_LEN: usize = 64;
const MAX_DERIVED_PART_LEN: usize = 32;
const MAX_PACKAGE_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a valid name: use 1-{MAX_KEY_LEN} of a-z, 0-9, `.`, `_`, `-`, starting with a letter or digit"
)]
pub struct KeyError(String);

/// The aggregation key of a command: dashboard grouping now, job sizing later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// Accepts a recipe-chosen key: 1-64 of `a-z 0-9 . _ -`, starting with a
    /// letter or digit.
    pub fn parse(text: &str) -> Result<Key, KeyError> {
        let starts_well = text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
        let is_valid = starts_well && text.len() <= MAX_KEY_LEN && text.bytes().all(is_key_byte);

        if !is_valid {
            return Err(KeyError(text.to_string()));
        }
        Ok(Key(text.to_string()))
    }

    /// Derives a key from a command line: the program's base name plus its
    /// first subcommand-like argument, e.g. `cargo +nightly test -p x` gives
    /// `cargo-test` and `bun run build` gives `bun-run`.
    pub fn derive(command: &[OsString]) -> Key {
        let program = command
            .first()
            .and_then(|program| Path::new(program).file_name())
            .map(|name| sanitize(&name.to_string_lossy()))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "command".to_string());

        let subcommand = command
            .iter()
            .skip(1)
            .filter_map(|argument| argument.to_str())
            .find(|argument| is_subcommand_like(argument));

        let key = match subcommand {
            Some(subcommand) => format!("{program}-{subcommand}"),
            None => program,
        };
        Key(key)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_key_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
}

/// A subcommand is a short lowercase word: not a flag, toolchain (`+nightly`),
/// path, assignment or free text.
fn is_subcommand_like(argument: &str) -> bool {
    let starts_with_letter = argument
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase());

    starts_with_letter
        && argument.len() <= MAX_DERIVED_PART_LEN
        && argument.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        })
}

/// Lowercases and keeps only key characters, so a program name such as
/// `Cargo.EXE` still yields a valid key part.
fn sanitize(text: &str) -> String {
    text.to_ascii_lowercase()
        .bytes()
        .filter(|byte| is_key_byte(*byte))
        .take(MAX_DERIVED_PART_LEN)
        .map(char::from)
        .collect()
}

/// The Cargo package a command targets (`-p x`, `-px`, `--package x`,
/// `--package=x`), if it names exactly one shape-valid package. Several
/// packages give `multiple`, so the label stays bounded.
pub fn package(command: &[OsString]) -> Option<String> {
    let mut packages = Vec::new();
    let mut arguments = command.iter().filter_map(|argument| argument.to_str());

    while let Some(argument) = arguments.next() {
        if argument == "--" {
            break;
        }

        let value = match argument {
            "-p" | "--package" => arguments.next(),
            _ => argument
                .strip_prefix("--package=")
                .or_else(|| argument.strip_prefix("-p").filter(|rest| !rest.is_empty())),
        };
        if let Some(value) = value {
            packages.push(value);
        }
    }

    match packages.as_slice() {
        [] => None,
        [single] if is_package_name(single) => Some((*single).to_string()),
        [_] => Some("other".to_string()),
        _ => Some("multiple".to_string()),
    }
}

fn is_package_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_PACKAGE_LEN
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

#[cfg(test)]
mod test;
