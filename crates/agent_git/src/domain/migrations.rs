//! Brain migrations (`docs/design/brain-migrations.md`): numbered changes
//! Macro asks a teammate to make to its own repository.
//!
//! A migration's source is `packages/teammate/.migrations/<NN>/`: a manifest,
//! `MIGRATION.md` (YAML frontmatter and an explanation for the owner), and
//! its program, `main.ts`. Asking a teammate commits both into its repository
//! under `.migrations/<NN>/`, the manifest marked `status: requested`; the
//! teammate decides, runs it or not, and writes its answer into the same
//! frontmatter. The service only asks and indexes: after every accepted push
//! it re-reads the manifests whose blob changed into
//! `teammate_repo_migration`.

pub mod service;

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, SecondsFormat, Utc};
use nom::Parser as _;
use nom::bytes::complete::{tag, take_until};
use serde::{Deserialize, Serialize};

/// Where migrations live, in a brain and in the source.
pub const MIGRATIONS_DIRECTORY: &str = ".migrations";
/// A migration's manifest file.
pub const MANIFEST_FILE: &str = "MIGRATION.md";
/// A migration's program file.
pub const PROGRAM_FILE: &str = "main.ts";

/// Frontmatter keys the teammate or Macro write; a source manifest has none.
const STATE_KEYS: [&str; 6] = [
    "status",
    "requested_at",
    "decided_at",
    "decided_by",
    "reason",
    "commit",
];
const STATUS_KEY: &str = "status";
const REQUESTED_AT_KEY: &str = "requested_at";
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

    /// `.migrations/<NN>/MIGRATION.md`.
    pub fn manifest_path(self) -> String {
        format!("{MIGRATIONS_DIRECTORY}/{}/{MANIFEST_FILE}", self.folder())
    }

    /// `.migrations/<NN>/main.ts`.
    pub fn program_path(self) -> String {
        format!("{MIGRATIONS_DIRECTORY}/{}/{PROGRAM_FILE}", self.folder())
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

/// Where a teammate stands on a migration it was asked to run.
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
    /// Asked; no answer yet.
    Requested,
    /// Run as written.
    Applied,
    /// Run after the teammate changed its program to fit its brain.
    Adapted,
    /// Not run, for the manifest's `reason`.
    Declined,
    /// Run, and it threw; the manifest's `reason` says why.
    Failed,
}

/// A manifest's frontmatter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    /// Its number; equals its folder.
    pub number: MigrationNumber,
    /// One line naming the change.
    pub title: String,
    /// Why, in a sentence or two for the owner.
    pub why: String,
    /// The teammate runtime that expects the new shape (`>=0.3.0`).
    #[serde(default)]
    pub requires: Option<String>,
    /// The paths it may change.
    pub touches: Vec<String>,
    /// Whether the teammate asks its owner before running it.
    pub ask_owner: bool,
    /// Whether reverting its commit undoes it.
    pub reversible: bool,
    /// Absent in the source; set once asked.
    #[serde(default)]
    pub status: Option<MigrationStatus>,
    /// When Macro last asked.
    #[serde(default)]
    pub requested_at: Option<DateTime<Utc>>,
    /// When the teammate answered.
    #[serde(default)]
    pub decided_at: Option<DateTime<Utc>>,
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

/// A manifest that can't be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// No `---` fenced frontmatter at the top.
    #[error("MIGRATION.md must start with YAML frontmatter between --- lines")]
    NoFrontmatter,
    /// The frontmatter isn't the manifest's YAML.
    #[error("MIGRATION.md frontmatter: {0}")]
    Yaml(#[from] serde_yaml::Error),
    /// The frontmatter isn't a mapping.
    #[error("MIGRATION.md frontmatter must be a mapping")]
    NotAMapping,
    /// Its number is not its folder's.
    #[error("MIGRATION.md says number {said}, its folder is {folder}")]
    WrongNumber {
        /// The manifest's number.
        said: MigrationNumber,
        /// The folder's.
        folder: MigrationNumber,
    },
    /// An asked manifest without its status or time.
    #[error("an asked MIGRATION.md needs status and requested_at")]
    NotAsked,
    /// A reminder for a migration that is no longer waiting.
    #[error("MIGRATION.md is {0}, not requested")]
    NotWaiting(MigrationStatus),
}

/// The frontmatter's YAML and the body after it.
fn split_frontmatter(text: &str) -> Result<(&str, &str), ManifestError> {
    let parsed: nom::IResult<&str, (&str, &str, &str)> = (
        tag(FRONTMATTER_FENCE),
        take_until(FRONTMATTER_END),
        tag(FRONTMATTER_END),
    )
        .parse(text);
    let (body, (_, frontmatter, _)) = parsed.map_err(|_| ManifestError::NoFrontmatter)?;
    Ok((frontmatter, body))
}

/// Read a manifest's frontmatter.
pub fn parse_manifest(text: &str) -> Result<Manifest, ManifestError> {
    let (frontmatter, _) = split_frontmatter(text)?;
    Ok(serde_yaml::from_str(frontmatter)?)
}

fn timestamp(at: DateTime<Utc>) -> serde_yaml::Value {
    serde_yaml::Value::String(at.to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// Rewrite the frontmatter's mapping, keeping its other keys in order and
/// the body as it was.
fn rewrite_frontmatter(
    text: &str,
    change: impl FnOnce(&mut serde_yaml::Mapping) -> Result<(), ManifestError>,
) -> Result<String, ManifestError> {
    let (frontmatter, body) = split_frontmatter(text)?;
    let serde_yaml::Value::Mapping(mut mapping) = serde_yaml::from_str(frontmatter)? else {
        return Err(ManifestError::NotAMapping);
    };
    change(&mut mapping)?;
    let yaml = serde_yaml::to_string(&mapping)?;
    Ok(format!(
        "{FRONTMATTER_FENCE}{yaml}{FRONTMATTER_FENCE}{body}"
    ))
}

/// The manifest as committed into a brain: the source's, asked now, with no
/// earlier answer.
pub fn requested_manifest(
    source: &str,
    requested_at: DateTime<Utc>,
) -> Result<String, ManifestError> {
    rewrite_frontmatter(source, |mapping| {
        for key in STATE_KEYS {
            mapping.remove(key);
        }
        mapping.insert(
            STATUS_KEY.into(),
            MigrationStatus::Requested.as_ref().into(),
        );
        mapping.insert(REQUESTED_AT_KEY.into(), timestamp(requested_at));
        Ok(())
    })
}

/// A brain's manifest asked again: only `requested_at` changes, and only
/// while it waits for an answer.
pub fn reminded_manifest(
    current: &str,
    requested_at: DateTime<Utc>,
) -> Result<String, ManifestError> {
    let status = parse_manifest(current)?.status;
    match status {
        Some(MigrationStatus::Requested) => {}
        Some(other) => return Err(ManifestError::NotWaiting(other)),
        None => return Err(ManifestError::NotAsked),
    }
    rewrite_frontmatter(current, |mapping| {
        mapping.insert(REQUESTED_AT_KEY.into(), timestamp(requested_at));
        Ok(())
    })
}

/// A migration as the build embeds it from `packages/teammate/.migrations`.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedMigration {
    /// Its folder (`02`).
    pub folder: &'static str,
    /// `MIGRATION.md`.
    pub manifest: &'static str,
    /// `main.ts`.
    pub program: &'static str,
}

/// Every migration in `packages/teammate/.migrations`, by folder.
pub const BRAIN_MIGRATIONS: &[EmbeddedMigration] =
    include!(concat!(env!("OUT_DIR"), "/brain_migrations.rs"));

/// One migration this build can ask for.
#[derive(Debug, Clone)]
pub struct BrainMigration {
    /// Its number.
    pub number: MigrationNumber,
    /// Its source frontmatter.
    pub manifest: Manifest,
    /// Its source `MIGRATION.md`.
    pub manifest_text: &'static str,
    /// Its `main.ts`.
    pub program: &'static str,
}

/// A source migration that can't be asked for.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Its folder isn't a number.
    #[error("migration folder {0:?} is not a zero-padded number")]
    Folder(String),
    /// Its manifest doesn't read.
    #[error("migration {number}: {source}")]
    Manifest {
        /// The migration.
        number: MigrationNumber,
        /// Why.
        source: ManifestError,
    },
    /// Its source manifest carries state, which only a brain's may.
    #[error("migration {0}: the source MIGRATION.md must not set status or other state fields")]
    SourceState(MigrationNumber),
    /// A field it needs is empty or more than one line.
    #[error("migration {number}: {field} must be one non-empty line")]
    Field {
        /// The migration.
        number: MigrationNumber,
        /// The field.
        field: &'static str,
    },
    /// It names nothing it may change.
    #[error("migration {0}: touches must name at least one path")]
    NoTouches(MigrationNumber),
}

fn one_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains('\n')
}

impl BrainMigration {
    fn from_embedded(embedded: &EmbeddedMigration) -> Result<Self, CatalogError> {
        let number = MigrationNumber::from_folder(embedded.folder)
            .map_err(|_| CatalogError::Folder(embedded.folder.to_owned()))?;
        let manifest = parse_manifest(embedded.manifest)
            .map_err(|source| CatalogError::Manifest { number, source })?;
        if manifest.number != number {
            return Err(CatalogError::Manifest {
                number,
                source: ManifestError::WrongNumber {
                    said: manifest.number,
                    folder: number,
                },
            });
        }
        if manifest.status.is_some()
            || manifest.requested_at.is_some()
            || manifest.decided_at.is_some()
            || manifest.decided_by.is_some()
            || manifest.reason.is_some()
            || manifest.commit.is_some()
        {
            return Err(CatalogError::SourceState(number));
        }
        if !one_line(&manifest.title) {
            return Err(CatalogError::Field {
                number,
                field: "title",
            });
        }
        if manifest.why.trim().is_empty() {
            return Err(CatalogError::Field {
                number,
                field: "why",
            });
        }
        if manifest.touches.is_empty() || manifest.touches.iter().any(|path| !one_line(path)) {
            return Err(CatalogError::NoTouches(number));
        }
        Ok(Self {
            number,
            manifest,
            manifest_text: embedded.manifest,
            program: embedded.program,
        })
    }
}

/// The migrations this build can ask for, in order.
#[derive(Debug, Clone)]
pub struct MigrationCatalog {
    migrations: Vec<BrainMigration>,
}

impl MigrationCatalog {
    /// Check every embedded migration; one that can't be asked for fails
    /// the whole catalog, at startup.
    pub fn new(embedded: &[EmbeddedMigration]) -> Result<Self, CatalogError> {
        let mut migrations = embedded
            .iter()
            .map(BrainMigration::from_embedded)
            .collect::<Result<Vec<_>, _>>()?;
        // A number has one folder name, so two folders are two numbers.
        migrations.sort_by_key(|migration| migration.number);
        Ok(Self { migrations })
    }

    /// One migration.
    pub fn get(&self, number: MigrationNumber) -> Option<&BrainMigration> {
        self.migrations
            .iter()
            .find(|migration| migration.number == number)
    }

    /// Every migration, in order.
    pub fn iter(&self) -> impl Iterator<Item = &BrainMigration> {
        self.migrations.iter()
    }
}

/// A manifest on `main`: its migration (the folder) and git blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    /// The migration, from its folder.
    pub number: MigrationNumber,
    /// The manifest's git blob id.
    pub blob_sha: String,
}

/// The manifests on `main` at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestListing {
    /// The commit `main` pointed at.
    pub commit_sha: String,
    /// Every manifest there.
    pub files: Vec<ManifestFile>,
}

/// One migration's row, as a brain's manifest says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedMigration {
    /// The migration.
    pub number: MigrationNumber,
    /// Where the teammate stands.
    pub status: MigrationStatus,
    /// When Macro last asked.
    pub requested_at: DateTime<Utc>,
    /// When it answered.
    pub decided_at: Option<DateTime<Utc>>,
    /// Who answered.
    pub decided_by: Option<String>,
    /// Why it declined or failed, or a note.
    pub reason: Option<String>,
    /// The commit that applied it.
    pub commit_sha: Option<String>,
    /// The manifest's git blob.
    pub manifest_blob: String,
}

/// A brain's manifest as its index row.
pub fn index_row(file: &ManifestFile, contents: &[u8]) -> Result<IndexedMigration, ManifestError> {
    let text = std::str::from_utf8(contents).map_err(|_| ManifestError::NoFrontmatter)?;
    let manifest = parse_manifest(text)?;
    if manifest.number != file.number {
        return Err(ManifestError::WrongNumber {
            said: manifest.number,
            folder: file.number,
        });
    }
    let (Some(status), Some(requested_at)) = (manifest.status, manifest.requested_at) else {
        return Err(ManifestError::NotAsked);
    };
    Ok(IndexedMigration {
        number: file.number,
        status,
        requested_at,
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
    /// Manifests read and written to the index.
    pub changed: usize,
    /// Manifests that didn't parse, left out.
    pub invalid: usize,
    /// Rows whose manifest is gone from `main`.
    pub removed: usize,
}

#[cfg(test)]
mod test;
