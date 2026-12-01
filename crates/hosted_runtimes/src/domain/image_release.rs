//! The guest image release catalog: one immutable record per released image,
//! `firecracker-images/releases/<version>.json` in the Nix cache bucket,
//! which the `Firecracker image release` workflow creates on `main`. A record
//! names the commit the image was built from, the derivation, the image's
//! files with their digests (stored zstd-compressed beside it, under
//! `firecracker-images/macro-box/<version>/`) and the teammate runtime
//! version baked into it. The workflow numbers the patch itself:
//! `nix/macro-box/version.json` owns major.minor. Read through
//! [`crate::domain::ports::ImageReleaseCatalog`].

use semver::Version;
use serde::Deserialize;

use crate::domain::image_upgrade::{ImageFile, ImageFiles, ImageVersion};
use crate::domain::runtime_release::{MAX_RECORD_BYTES, parse_version};

/// Where the image release records live in the bucket.
pub const IMAGE_RELEASES_PREFIX: &str = "firecracker-images/releases/";

/// One released guest image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRelease {
    version: Version,
    source_sha: String,
    drv_path: String,
    files: ImageFiles,
    runtime_version: Version,
}

/// Why an image release record was refused.
#[derive(Debug, thiserror::Error)]
pub enum ImageReleaseError {
    /// Not JSON with the record's fields, or not the image's three files.
    #[error("not an image release record")]
    Json(#[from] serde_json::Error),
    /// Larger than [`MAX_RECORD_BYTES`].
    #[error("the record is {0} bytes, more than a release record holds")]
    TooLarge(usize),
    /// A version is not SemVer, or carries build metadata.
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
    /// `sourceSha` is not a full lowercase commit SHA.
    #[error("sourceSha is not a full commit SHA")]
    SourceSha,
    /// `drvPath` is not a Nix store derivation path.
    #[error("drvPath is not a derivation path")]
    DrvPath,
}

/// The fields the workflow writes; others are ignored, so a later workflow
/// may add more.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    version: String,
    source_sha: String,
    drv_path: String,
    files: ImageFiles,
    runtime_version: String,
}

fn version(text: &str) -> Result<Version, ImageReleaseError> {
    parse_version(text).map_err(|_| ImageReleaseError::Version(text.to_owned()))
}

/// The bucket key of `version`'s record.
pub fn image_release_key(version: &Version) -> String {
    format!("{IMAGE_RELEASES_PREFIX}{version}.json")
}

/// The released image versions among bucket keys, oldest first. A key under
/// [`IMAGE_RELEASES_PREFIX`] that names no release is skipped with a warning.
pub fn released_image_versions<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<Version> {
    let mut versions: Vec<Version> = keys
        .into_iter()
        .filter_map(|key| {
            let name = key.strip_prefix(IMAGE_RELEASES_PREFIX)?;
            let version = name
                .strip_suffix(".json")
                .and_then(|text| parse_version(text).ok());
            if version.is_none() {
                tracing::warn!(name, "skipping an image release key that names no version");
            }
            version
        })
        .collect();
    versions.sort();
    versions.dedup();
    versions
}

impl ImageRelease {
    /// Read the record stored at `expected`'s key.
    pub fn parse(expected: &Version, bytes: &[u8]) -> Result<Self, ImageReleaseError> {
        if bytes.len() > MAX_RECORD_BYTES {
            return Err(ImageReleaseError::TooLarge(bytes.len()));
        }
        let record: Record = serde_json::from_slice(bytes)?;
        let found = version(&record.version)?;
        if found != *expected {
            return Err(ImageReleaseError::WrongVersion {
                expected: expected.clone(),
                found,
            });
        }
        if !(record.source_sha.len() == 40
            && record
                .source_sha
                .bytes()
                .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')))
        {
            return Err(ImageReleaseError::SourceSha);
        }
        let derivation = record
            .drv_path
            .strip_prefix("/nix/store/")
            .and_then(|name| name.strip_suffix(".drv"));
        if !derivation.is_some_and(|name| !name.is_empty() && !name.contains('/')) {
            return Err(ImageReleaseError::DrvPath);
        }
        Ok(Self {
            version: found,
            source_sha: record.source_sha,
            drv_path: record.drv_path,
            files: record.files,
            runtime_version: version(&record.runtime_version)?,
        })
    }

    /// The release version.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// The image version hosts stage and computers boot,
    /// `macro-box/<version>`.
    pub fn image(&self) -> ImageVersion {
        ImageVersion::release(&self.version)
    }

    /// The commit on `main` the image was built from.
    pub fn source_sha(&self) -> &str {
        &self.source_sha
    }

    /// The `.#macro-box-firecracker` derivation it was built from.
    pub fn drv_path(&self) -> &str {
        &self.drv_path
    }

    /// The image's files and their digests.
    pub fn files(&self) -> &ImageFiles {
        &self.files
    }

    /// The `@macro-inc/teammate` version baked into the image: its major is
    /// the runtime major the image's agents can take.
    pub fn runtime_version(&self) -> &Version {
        &self.runtime_version
    }

    /// The bucket key of `file`, zstd-compressed.
    pub fn file_key(&self, file: &ImageFile) -> String {
        format!(
            "firecracker-images/{}/{}-{}.zst",
            self.image(),
            file.sha256.as_str(),
            file.name
        )
    }
}

/// Why the image catalog could not answer.
#[derive(Debug, thiserror::Error)]
pub enum ImageCatalogError {
    /// The bucket could not be read.
    #[error("the image release catalog could not be read")]
    Unavailable(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    /// The record exists but is not a valid release.
    #[error("image release {version} is malformed")]
    Malformed {
        /// The version whose record it is.
        version: Version,
        /// What is wrong with it.
        #[source]
        source: Box<ImageReleaseError>,
    },
}

/// [`ImageRelease::parse`], failing as the catalog does.
pub fn read_image_release(
    version: &Version,
    bytes: &[u8],
) -> Result<ImageRelease, ImageCatalogError> {
    ImageRelease::parse(version, bytes).map_err(|source| ImageCatalogError::Malformed {
        version: version.clone(),
        source: Box::new(source),
    })
}

#[cfg(test)]
mod test;
