//! The teammate runtime release catalog: one immutable record per released
//! runtime, `agent-runtime-bundles/releases/<version>.json`
//! in the Nix cache bucket, which the `Teammate runtime release` workflow
//! creates on `main`. A record names the commit whose bundle
//! (`agent-runtime-bundles/<sha>/runtime.tar.zst`) is that version, and the
//! bundle's SHA-256 and the derivation it was built from. The workflow
//! numbers the patch itself: `packages/teammate`'s `version` owns
//! major.minor. Read through [`crate::domain::ports::RuntimeReleaseCatalog`].

use semver::Version;
use serde::Deserialize;

/// Where the release records live in the bucket.
pub const RELEASES_PREFIX: &str = "agent-runtime-bundles/releases/";

/// A record larger than this is not one the workflow wrote.
pub const MAX_RECORD_BYTES: usize = 64 * 1024;

/// One released teammate runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRelease {
    version: Version,
    source_sha: String,
    digest: String,
    muppet_api: u64,
    major: u64,
    drv_path: String,
}

/// Why a release record was refused.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeReleaseError {
    /// Not JSON with the record's fields.
    #[error("not a release record")]
    Json(#[from] serde_json::Error),
    /// Larger than [`MAX_RECORD_BYTES`].
    #[error("the record is {0} bytes, more than a release record holds")]
    TooLarge(usize),
    /// The version is not SemVer, or carries build metadata, which would
    /// give two releases the same precedence.
    #[error("{0:?} is not a SemVer version without build metadata")]
    Version(String),
    /// The record names another version than its key.
    #[error("the record names version {found}, not {expected}")]
    WrongVersion {
        /// The version its key names.
        expected: Version,
        /// The version it holds.
        found: Version,
    },
    /// `major` is not the version's major.
    #[error("major {major} is not version {version}'s")]
    Major {
        /// The record's version.
        version: Version,
        /// The record's major.
        major: u64,
    },
    /// `sourceSha` is not a full lowercase commit SHA.
    #[error("sourceSha is not a full commit SHA")]
    SourceSha,
    /// `digest` is not a lowercase SHA-256.
    #[error("digest is not a SHA-256")]
    Digest,
    /// `drvPath` is not a Nix store derivation path.
    #[error("drvPath is not a derivation path")]
    DrvPath,
}

/// The fields the workflow writes; others (`packages`) are ignored, so a
/// later workflow may add more.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    version: String,
    source_sha: String,
    digest: String,
    muppet_api: u64,
    major: u64,
    drv_path: String,
}

fn lowercase_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// A release version: SemVer without build metadata.
pub fn parse_version(text: &str) -> Result<Version, RuntimeReleaseError> {
    Version::parse(text)
        .ok()
        .filter(|version| version.build.is_empty())
        .ok_or_else(|| RuntimeReleaseError::Version(text.to_owned()))
}

/// The bucket key of `version`'s record.
pub fn release_key(version: &Version) -> String {
    format!("{RELEASES_PREFIX}{version}.json")
}

/// The released versions among bucket keys, oldest first. A key under
/// [`RELEASES_PREFIX`] that names no release is skipped with a warning.
pub fn released_versions<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<Version> {
    let mut versions: Vec<Version> = keys
        .into_iter()
        .filter_map(|key| {
            let name = key.strip_prefix(RELEASES_PREFIX)?;
            let version = name
                .strip_suffix(".json")
                .and_then(|text| parse_version(text).ok());
            if version.is_none() {
                tracing::warn!(name, "skipping a runtime release key that names no version");
            }
            version
        })
        .collect();
    versions.sort();
    versions.dedup();
    versions
}

impl RuntimeRelease {
    /// Read the record stored at `expected`'s key.
    pub fn parse(expected: &Version, bytes: &[u8]) -> Result<Self, RuntimeReleaseError> {
        if bytes.len() > MAX_RECORD_BYTES {
            return Err(RuntimeReleaseError::TooLarge(bytes.len()));
        }
        let record: Record = serde_json::from_slice(bytes)?;
        let version = parse_version(&record.version)?;
        if version != *expected {
            return Err(RuntimeReleaseError::WrongVersion {
                expected: expected.clone(),
                found: version,
            });
        }
        if record.major != version.major {
            return Err(RuntimeReleaseError::Major {
                version,
                major: record.major,
            });
        }
        if !lowercase_hex(&record.source_sha, 40) {
            return Err(RuntimeReleaseError::SourceSha);
        }
        if !lowercase_hex(&record.digest, 64) {
            return Err(RuntimeReleaseError::Digest);
        }
        let derivation = record
            .drv_path
            .strip_prefix("/nix/store/")
            .and_then(|name| name.strip_suffix(".drv"));
        if !derivation.is_some_and(|name| !name.is_empty() && !name.contains('/')) {
            return Err(RuntimeReleaseError::DrvPath);
        }
        Ok(Self {
            version,
            source_sha: record.source_sha,
            digest: record.digest,
            muppet_api: record.muppet_api,
            major: record.major,
            drv_path: record.drv_path,
        })
    }

    /// The `packages/teammate` version.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The commit on `main` whose bundle this release is.
    pub fn source_sha(&self) -> &str {
        &self.source_sha
    }

    /// The SHA-256 of the bundle's `runtime.tar.zst`, lowercase hex.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// Its bundle's identity.
    pub fn identity(&self) -> crate::domain::runtime_update::BundleIdentity {
        crate::domain::runtime_update::BundleIdentity {
            commit: self.source_sha.clone(),
            digest: self.digest.clone(),
        }
    }

    /// Its bundle, downloaded from `url`.
    pub fn bundle(&self, url: String) -> crate::domain::runtime_update::RuntimeBundle {
        crate::domain::runtime_update::RuntimeBundle {
            version: self.source_sha.clone(),
            digest: self.digest.clone(),
            url,
        }
    }

    /// The muppet API level the runtime ships.
    pub fn muppet_api(&self) -> u64 {
        self.muppet_api
    }

    /// The version's major: a new major means a template dependency change,
    /// which an agent on the old template can't take.
    pub fn major(&self) -> u64 {
        self.major
    }

    /// The `.#macro-agent-runtime` derivation the release was built from.
    pub fn drv_path(&self) -> &str {
        &self.drv_path
    }

    /// The bundle's archive key in the bucket.
    pub fn bundle_key(&self) -> String {
        format!("agent-runtime-bundles/{}/runtime.tar.zst", self.source_sha)
    }
}

/// Why the catalog could not answer.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeCatalogError {
    /// The bucket could not be read.
    #[error("the runtime release catalog could not be read")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    /// The record exists but is not a valid release.
    #[error("runtime release {version} is malformed")]
    Malformed {
        /// The version whose record it is.
        version: Version,
        /// What is wrong with it.
        #[source]
        source: Box<RuntimeReleaseError>,
    },
}

/// [`RuntimeRelease::parse`], failing as the catalog does.
pub fn read_release(
    version: &Version,
    bytes: &[u8],
) -> Result<RuntimeRelease, RuntimeCatalogError> {
    RuntimeRelease::parse(version, bytes).map_err(|source| RuntimeCatalogError::Malformed {
        version: version.clone(),
        source: Box::new(source),
    })
}

#[cfg(test)]
mod test;
