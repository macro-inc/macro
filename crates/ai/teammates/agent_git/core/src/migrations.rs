//! Brain migrations (`docs/design/brain-migrations.md`): numbered changes a
//! teammate may make to its own repository.
//!
//! Migrations ship in the teammate runtime (`packages/teammate/.migrations`);
//! the teammate asks its owner, then applies, adapts or declines each one and
//! records its answer in its repository as `.migrations/<NN>/MIGRATION.md`
//! (YAML frontmatter). This service never runs or asks for them: after every
//! accepted push it re-reads the records whose blob changed into
//! `teammate_repo_migration`, so Macro can see who answered what.

pub mod service;

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use nom::Parser as _;
use nom::bytes::complete::{tag, take_until};
use serde::{Deserialize, Serialize};

/// Where a brain keeps its answered migrations.
pub const MIGRATIONS_DIRECTORY: &str = ".migrations";
/// A migration's manifest, and in a brain its record.
pub const MANIFEST_FILE: &str = "MIGRATION.md";

const FRONTMATTER_FENCE: &str = "---\n";
const FRONTMATTER_END: &str = "\n---\n";
/// Shortest folder name: `01`.
const NUMBER_WIDTH: usize = 2;

/// A migration's number: its order, and its folder (`02`, `100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct MigrationNumber(u32);

/// Not a migration number: zero, or a folder name that isn't its padded form.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a migration number is a positive integer, its folder zero-padded to two digits")]
pub struct InvalidMigrationNumber;

impl MigrationNumber {
    /// A positive number.
    pub fn new(number: u32) -> Result<Self, InvalidMigrationNumber> {
        if number == 0 {
            return Err(InvalidMigrationNumber);
        }
        Ok(Self(number))
    }

    /// The number.
    pub fn get(self) -> u32 {
        self.0
    }

    /// The folder it lives in: `.migrations/<folder>/`.
    pub fn folder(self) -> String {
        format!("{:0width$}", self.0, width = NUMBER_WIDTH)
    }

    /// Parse a folder name; only the number's own padded form is one.
    pub fn from_folder(folder: &str) -> Result<Self, InvalidMigrationNumber> {
        let number = folder.parse::<u32>().map_err(|_| InvalidMigrationNumber)?;
        let parsed = Self::new(number)?;
        if parsed.folder() != folder {
            return Err(InvalidMigrationNumber);
        }
        Ok(parsed)
    }
}

impl TryFrom<u32> for MigrationNumber {
    type Error = InvalidMigrationNumber;

    fn try_from(number: u32) -> Result<Self, Self::Error> {
        Self::new(number)
    }
}

impl From<MigrationNumber> for u32 {
    fn from(number: MigrationNumber) -> Self {
        number.0
    }
}

impl FromStr for MigrationNumber {
    type Err = InvalidMigrationNumber;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::new(text.parse::<u32>().map_err(|_| InvalidMigrationNumber)?)
    }
}

impl fmt::Display for MigrationNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.folder())
    }
}

/// How a teammate answered a migration.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::AsRefStr,
    strum::EnumString,
    strum::Display,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum MigrationStatus {
    /// Run as written.
    Applied,
    /// Run after the teammate changed its program to fit its brain.
    Adapted,
    /// Not run, for the record's `reason`.
    Declined,
    /// Run, and it threw; the record's `reason` says why.
    Failed,
}

/// What the index reads from a brain's record; the other keys are the
/// migration's and the teammate's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// Its number; equals its folder.
    pub number: MigrationNumber,
    /// The answer.
    pub status: MigrationStatus,
    /// When the teammate answered.
    pub decided_at: DateTime<Utc>,
    /// Who answered: the agent, or the owner whose answer it acted on.
    #[serde(default)]
    pub decided_by: Option<String>,
    /// Why it declined or failed, or a note.
    #[serde(default)]
    pub reason: Option<String>,
    /// The commit that applied it.
    #[serde(default)]
    pub commit: Option<String>,
}

/// A record that can't be read.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// Not UTF-8, or no `---` fenced frontmatter at the top.
    #[error("MIGRATION.md must start with YAML frontmatter between --- lines")]
    NoFrontmatter,
    /// The frontmatter isn't a record's YAML.
    #[error("MIGRATION.md frontmatter: {0}")]
    Yaml(#[from] serde_yaml::Error),
    /// Its number is not its folder's.
    #[error("MIGRATION.md says number {said}, its folder is {folder}")]
    WrongNumber {
        /// The record's number.
        said: MigrationNumber,
        /// The folder's.
        folder: MigrationNumber,
    },
}

/// Read a record's frontmatter.
pub fn parse_manifest(text: &str) -> Result<Manifest, ManifestError> {
    let parsed: nom::IResult<&str, (&str, &str, &str)> = (
        tag(FRONTMATTER_FENCE),
        take_until(FRONTMATTER_END),
        tag(FRONTMATTER_END),
    )
        .parse(text);
    let (_, (_, frontmatter, _)) = parsed.map_err(|_| ManifestError::NoFrontmatter)?;
    Ok(serde_yaml::from_str(frontmatter)?)
}

/// A record on `main`: its migration (the folder) and git blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    /// The migration, from its folder.
    pub number: MigrationNumber,
    /// The record's git blob id.
    pub blob_sha: String,
}

/// The records on `main` at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestListing {
    /// The commit `main` pointed at.
    pub commit_sha: String,
    /// Every record there.
    pub files: Vec<ManifestFile>,
}

/// One migration's row, as a brain's record says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedMigration {
    /// The migration.
    pub number: MigrationNumber,
    /// The answer.
    pub status: MigrationStatus,
    /// When it answered.
    pub decided_at: DateTime<Utc>,
    /// Who answered.
    pub decided_by: Option<String>,
    /// Why it declined or failed, or a note.
    pub reason: Option<String>,
    /// The commit that applied it.
    pub commit_sha: Option<String>,
    /// The record's git blob.
    pub manifest_blob: String,
}

/// A brain's record as its index row.
pub fn index_row(file: &ManifestFile, contents: &[u8]) -> Result<IndexedMigration, ManifestError> {
    let text = std::str::from_utf8(contents).map_err(|_| ManifestError::NoFrontmatter)?;
    let manifest = parse_manifest(text)?;
    if manifest.number != file.number {
        return Err(ManifestError::WrongNumber {
            said: manifest.number,
            folder: file.number,
        });
    }
    Ok(IndexedMigration {
        number: file.number,
        status: manifest.status,
        decided_at: manifest.decided_at,
        decided_by: manifest.decided_by,
        reason: manifest.reason,
        commit_sha: manifest.commit,
        manifest_blob: file.blob_sha.clone(),
    })
}

/// What one index pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationIndexOutcome {
    /// Records read and written to the index.
    pub changed: usize,
    /// Records that didn't parse, left out.
    pub invalid: usize,
    /// Rows whose record is gone from `main`.
    pub removed: usize,
}

#[cfg(test)]
mod test;
