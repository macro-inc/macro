//! Expected resource sizing a recipe passes to mj (`--cpus`, `--mem`, `--io`,
//! `--placement`) for build telemetry now and cluster scheduling later.

use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

use strum::IntoStaticStr;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;
const TIB: u64 = 1024 * GIB;

/// Maximum I/O concurrency weight accepted by `--io`.
pub const MAX_IO: u8 = 16;

/// Expected peak memory in bytes, parsed from a positive integer and binary unit
/// (`K`/`Ki`/`KiB`, `M`/`Mi`/`MiB`, `G`/`Gi`/`GiB`, `T`/`Ti`/`TiB`, case-insensitive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MemorySize(u64);

impl MemorySize {
    pub fn bytes(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemorySizeError {
    #[error("memory size cannot be empty")]
    Empty,
    #[error(
        "`{0}` is not a valid memory size: use a positive integer with a binary unit (K, Ki, KiB, M, Mi, MiB, G, Gi, GiB, T, Ti, TiB)"
    )]
    Format(String),
    #[error("memory size `{0}` must be greater than zero")]
    Zero(String),
    #[error("memory size `{0}` overflows 64-bit bytes")]
    Overflow(String),
}

impl FromStr for MemorySize {
    type Err = MemorySizeError;

    fn from_str(text: &str) -> Result<MemorySize, MemorySizeError> {
        if text.is_empty() {
            return Err(MemorySizeError::Empty);
        }

        let split = text
            .bytes()
            .position(|byte| !byte.is_ascii_digit())
            .unwrap_or(text.len());
        let (digits, suffix) = text.split_at(split);
        if digits.is_empty() || suffix.is_empty() {
            return Err(MemorySizeError::Format(text.to_string()));
        }

        let multiplier = match suffix.to_ascii_lowercase().as_str() {
            "k" | "ki" | "kib" => KIB,
            "m" | "mi" | "mib" => MIB,
            "g" | "gi" | "gib" => GIB,
            "t" | "ti" | "tib" => TIB,
            _ => return Err(MemorySizeError::Format(text.to_string())),
        };

        let count: u64 = digits
            .parse()
            .map_err(|_| MemorySizeError::Overflow(text.to_string()))?;
        if count == 0 {
            return Err(MemorySizeError::Zero(text.to_string()));
        }

        let bytes = count
            .checked_mul(multiplier)
            .ok_or_else(|| MemorySizeError::Overflow(text.to_string()))?;
        Ok(MemorySize(bytes))
    }
}

/// Whether a command may be scheduled remotely (`any`) or must stay on the
/// caller's host (`local-only`). Defaults to `LocalOnly` so an unsized command
/// is never offloaded without explicit opt-in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum Placement {
    Any,
    #[default]
    LocalOnly,
}

impl Placement {
    pub fn as_str(self) -> &'static str {
        self.into()
    }
}

impl fmt::Display for Placement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a valid placement: expected `any` or `local-only`")]
pub struct PlacementError(String);

impl FromStr for Placement {
    type Err = PlacementError;

    fn from_str(text: &str) -> Result<Placement, PlacementError> {
        match text {
            "any" => Ok(Placement::Any),
            "local-only" => Ok(Placement::LocalOnly),
            _ => Err(PlacementError(text.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a valid I/O weight: use an integer from 0 to {MAX_IO}")]
pub struct IoError(String);

/// Parses an `--io` concurrency weight (`0..=16`).
pub fn parse_io(text: &str) -> Result<u8, IoError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(IoError(text.to_string()));
    }
    let value = text.parse::<u8>().map_err(|_| IoError(text.to_string()))?;
    if value > MAX_IO {
        return Err(IoError(text.to_string()));
    }
    Ok(value)
}

/// Optional expected resource sizing declared by a recipe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpectedResources {
    pub cpus: Option<NonZeroU16>,
    pub memory: Option<MemorySize>,
    pub io: Option<u8>,
    pub placement: Option<Placement>,
}

#[cfg(test)]
mod test;
