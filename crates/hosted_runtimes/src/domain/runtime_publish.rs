//! Publishing a teammate runtime release to the catalog: what the `Teammate
//! runtime release` workflow runs on `main` (`teammates_admin runtime
//! publish`), straight against the bucket with CI's credentials. Releases
//! are build artifacts every environment reads; no control plane writes
//! them.
//!
//! `packages/teammate`'s `version` owns major.minor. A release takes the
//! next patch of its major.minor (the version as written for the first
//! one), so patches are contiguous and a revert is released again, as the
//! newest. [`Publisher::plan`] runs before the build: a runtime whose
//! derivation is the newest release's needs no build.
//! [`Publisher::publish`] runs after it: nothing is published when the
//! newest release has the same archive. Every object is created once and
//! never overwritten:
//!
//! - `agent-runtime-bundles/<sha>/{runtime.tar.zst,manifest.json}`, the bundle;
//! - `agent-runtime-bundles/contracts/<major>.json`, the template contract a
//!   major was first released with; a later release of that major with
//!   another one is refused;
//! - `agent-runtime-bundles/releases/<version>.json`, the release.
//!
//! The bucket can't be listed with CI's key, so the newest patch is found by
//! reading keys (O(log n) reads): never delete or edit a release record or a
//! contract. Releases follow `main`'s history: a run of an older commit
//! can't release after a newer one.

use std::future::Future;
use std::path::PathBuf;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::domain::runtime_release::{
    RuntimeCatalogError, RuntimeRelease, RuntimeReleaseError, read_release, release_key,
};

#[cfg(test)]
mod test;

/// Where bundles, contracts and releases live in the bucket.
pub const BUNDLES_PREFIX: &str = "agent-runtime-bundles";

/// The most patches one major.minor may hold.
pub const MAX_PATCHES: u64 = 100_000;

/// How many patches one run tries to claim when other runs take them first.
pub const MAX_CLAIMS: u64 = 5;

fn lowercase_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// A full commit SHA, lowercase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceSha(String);

impl TryFrom<String> for SourceSha {
    type Error = PublishInputError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if lowercase_hex(&value, 40) {
            Ok(Self(value))
        } else {
            Err(PublishInputError::SourceSha)
        }
    }
}

impl From<SourceSha> for String {
    fn from(sha: SourceSha) -> Self {
        sha.0
    }
}

impl SourceSha {
    /// The SHA as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SourceSha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A SHA-256, lowercase hex: a bundle's digest or a template contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Hex(String);

impl TryFrom<String> for Sha256Hex {
    type Error = PublishInputError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if lowercase_hex(&value, 64) {
            Ok(Self(value))
        } else {
            Err(PublishInputError::Sha256)
        }
    }
}

impl From<Sha256Hex> for String {
    fn from(hex: Sha256Hex) -> Self {
        hex.0
    }
}

impl Sha256Hex {
    /// The hex text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A Nix store derivation path, `/nix/store/<name>.drv`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DrvPath(String);

impl TryFrom<String> for DrvPath {
    type Error = PublishInputError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let name = value
            .strip_prefix("/nix/store/")
            .and_then(|name| name.strip_suffix(".drv"));
        if name.is_some_and(|name| !name.is_empty() && !name.contains('/')) {
            Ok(Self(value))
        } else {
            Err(PublishInputError::DrvPath)
        }
    }
}

impl From<DrvPath> for String {
    fn from(path: DrvPath) -> Self {
        path.0
    }
}

impl DrvPath {
    /// The path as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `packages/teammate`'s version: major.minor.patch, with no prerelease or
/// build metadata. Its major.minor is the release line; its patch is the
/// line's first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageVersion(Version);

impl PackageVersion {
    /// Parse `packages/teammate/package.json`'s `version`.
    pub fn parse(text: &str) -> Result<Self, PublishInputError> {
        Version::parse(text)
            .ok()
            .filter(|version| version.pre.is_empty() && version.build.is_empty())
            .map(Self)
            .ok_or_else(|| PublishInputError::PackageVersion(text.to_owned()))
    }

    /// The version.
    pub fn version(&self) -> &Version {
        &self.0
    }

    fn patch(&self, patch: u64) -> Version {
        Version::new(self.0.major, self.0.minor, patch)
    }
}

/// An input to publishing that is not what it claims to be.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublishInputError {
    /// Not a full lowercase commit SHA.
    #[error("not a full lowercase commit SHA")]
    SourceSha,
    /// Not a lowercase SHA-256.
    #[error("not a lowercase SHA-256")]
    Sha256,
    /// Not a Nix store derivation path.
    #[error("not a Nix store derivation path")]
    DrvPath,
    /// Not major.minor.patch.
    #[error(
        "\"version\" {0} must be major.minor.patch; releases publish no prereleases or build metadata"
    )]
    PackageVersion(String),
}

/// The packages a runtime ships, by version, from its manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleasePackages {
    /// `@macro-inc/muppet`.
    pub muppet: String,
    /// `@macro-inc/observability`.
    pub observability: String,
    /// `@macro-inc/sdk`.
    pub sdk: String,
    /// `@macro-inc/teammate`.
    pub teammate: String,
}

/// A built bundle's `manifest.json`, as `agent_runtime_pack.sh` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleManifest {
    /// The commit the bundle was built from.
    pub version: SourceSha,
    /// The SHA-256 of `runtime.tar.zst`.
    pub digest: Sha256Hex,
    /// The muppet API level the runtime ships.
    pub muppet_api: u64,
    /// `@macro-inc/teammate`'s version.
    pub teammate_version: String,
    /// `@macro-inc/muppet`'s version.
    pub muppet_version: String,
    /// `@macro-inc/sdk`'s version.
    pub sdk_version: String,
    /// `@macro-inc/observability`'s version.
    pub observability_version: String,
}

/// A built bundle, on disk.
#[derive(Debug, Clone)]
pub struct BuiltBundle {
    /// Its manifest.
    pub manifest: BundleManifest,
    /// `manifest.json`'s bytes, as published.
    pub manifest_bytes: Vec<u8>,
    /// `runtime.tar.zst`.
    pub archive: PathBuf,
    /// `runtime.tar`, the archive uncompressed: compared with the newest
    /// release's, since another zstd may compress the same archive to other
    /// bytes.
    pub tar: PathBuf,
}

/// A release record: `releases/<version>.json`. Fields in the order `jq -S`
/// wrote them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseRecord {
    /// The bundle archive's SHA-256.
    pub digest: Sha256Hex,
    /// The derivation it was built from.
    pub drv_path: DrvPath,
    /// The version's major.
    pub major: u64,
    /// The muppet API level it ships.
    pub muppet_api: u64,
    /// The packages it ships.
    pub packages: ReleasePackages,
    /// The commit whose bundle it is.
    pub source_sha: SourceSha,
    /// The template contract it was built with.
    pub template_contract: Sha256Hex,
    /// The release.
    #[serde(serialize_with = "serialize_version")]
    pub version: Version,
}

fn serialize_version<S: serde::Serializer>(
    version: &Version,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(version)
}

impl ReleaseRecord {
    /// The record's bytes, as stored: pretty JSON with a final newline.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec_pretty(self).expect("a release record serializes");
        bytes.push(b'\n');
        bytes
    }
}

/// `contracts/<major>.json`: the template contract a major was first
/// released with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedContract {
    /// The major.
    pub major: u64,
    /// Its template contract.
    pub template_contract: Sha256Hex,
}

impl PinnedContract {
    /// The contract's bytes, as stored.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec_pretty(self).expect("a contract serializes");
        bytes.push(b'\n');
        bytes
    }
}

/// A release record as this workflow wrote it: what the catalog reads
/// ([`read_release`]), and a `templateContract` and `packages` besides,
/// which control planes don't read but every record has.
pub fn read_published(
    version: &Version,
    bytes: &[u8],
) -> Result<RuntimeRelease, RuntimeCatalogError> {
    let release = read_release(version, bytes)?;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    #[expect(dead_code, reason = "only its fields' shapes are checked")]
    struct Published {
        template_contract: Sha256Hex,
        packages: serde_json::Map<String, serde_json::Value>,
    }
    serde_json::from_slice::<Published>(bytes).map_err(|error| RuntimeCatalogError::Malformed {
        version: version.clone(),
        source: Box::new(RuntimeReleaseError::Json(error)),
    })?;
    Ok(release)
}

/// The bucket key of `major`'s pinned contract.
pub fn contract_key(major: u64) -> String {
    format!("{BUNDLES_PREFIX}/contracts/{major}.json")
}

/// The bucket key of `name` in `source`'s bundle.
pub fn bundle_key(source: &SourceSha, name: &str) -> String {
    format!("{BUNDLES_PREFIX}/{source}/{name}")
}

/// What to create an object from.
#[derive(Debug, Clone)]
pub enum ObjectBody {
    /// These bytes.
    Bytes(Vec<u8>),
    /// This file's bytes.
    File(PathBuf),
}

/// Whether a create made the object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Created {
    /// It made it.
    Created,
    /// The key was already there; nothing was written.
    Exists,
}

/// The bucket failed, or an object in it is not what it should be.
#[derive(Debug, thiserror::Error)]
pub enum BucketError {
    /// The bucket could not be read or written.
    #[error("the runtime bucket failed on {key}")]
    Unavailable {
        /// The key.
        key: String,
        /// Why.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync + 'static>,
    },
    /// The catalog could not be read.
    #[error(transparent)]
    Catalog(#[from] RuntimeCatalogError),
    /// A local file could not be read.
    #[error("{path} could not be read")]
    File {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}

/// The runtime bucket, as CI's key reaches it: it reads and creates keys
/// under [`BUNDLES_PREFIX`], and can't list them. A key it can't read is
/// missing.
pub trait ReleaseBucket: Send + Sync {
    /// `version`'s release, or `None` when it has none.
    fn release(
        &self,
        version: &Version,
    ) -> impl Future<Output = Result<Option<RuntimeRelease>, BucketError>> + Send;

    /// `major`'s pinned contract, or `None` when it has none.
    fn contract(
        &self,
        major: u64,
    ) -> impl Future<Output = Result<Option<PinnedContract>, BucketError>> + Send;

    /// Create `key` from `body` unless it exists (`If-None-Match: *`).
    fn create(
        &self,
        key: &str,
        body: ObjectBody,
    ) -> impl Future<Output = Result<Created, BucketError>> + Send;

    /// The SHA-256 of the object at `key`, or `None` when it is missing.
    fn digest(
        &self,
        key: &str,
    ) -> impl Future<Output = Result<Option<Sha256Hex>, BucketError>> + Send;

    /// The bytes at `key`, or `None` when it is missing. For small objects.
    fn read(&self, key: &str) -> impl Future<Output = Result<Option<Vec<u8>>, BucketError>> + Send;

    /// Whether `source`'s published archive uncompresses to the bytes of
    /// the file `tar`.
    fn same_archive(
        &self,
        source: &SourceSha,
        tar: &std::path::Path,
    ) -> impl Future<Output = Result<bool, BucketError>> + Send;
}

/// `main`'s history, as the forge answers it.
pub trait SourceHistory: Send + Sync {
    /// Whether `descendant` (a commit SHA, or `main`) is `ancestor` or
    /// descends from it.
    fn descends(
        &self,
        ancestor: &SourceSha,
        descendant: &str,
    ) -> impl Future<Output = Result<bool, Box<dyn std::error::Error + Send + Sync + 'static>>> + Send;
}

/// Why a release was not published.
#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    /// The commit is not on `main`.
    #[error("{0} is not on main; teammate runtime releases come only from main's history")]
    NotOnMain(SourceSha),
    /// The commit is older than a release's.
    #[error(
        "{commit} is not a descendant of {released_from}, which released {version}; an old run can't release after a newer one. Dispatch the workflow from main to release main's tip"
    )]
    OlderThanRelease {
        /// The commit being released.
        commit: SourceSha,
        /// The commit that released `version`.
        released_from: String,
        /// The release.
        version: Version,
    },
    /// The template contract is not the one its major was released with.
    #[error(
        "packages/teammate/package.json: the template contract changed without a major bump (major {major} was released with another starter template dependency set or muppetApi); set \"version\" to {next}.0.0",
        next = .major + 1
    )]
    ContractChanged {
        /// The major.
        major: u64,
    },
    /// The built bundle is not this package version's, or not this commit's.
    #[error("the built runtime's {what} is {found}, not {expected}")]
    WrongBundle {
        /// What differs.
        what: &'static str,
        /// What the bundle says.
        found: String,
        /// What it should be.
        expected: String,
    },
    /// A key exists with other bytes than this run would write.
    #[error("{0} is already published with different bytes")]
    Conflicting(String),
    /// A key that exists can't be read back.
    #[error("{0} exists but can't be read")]
    Unreadable(String),
    /// Too many patches.
    #[error("{major}.{minor} has more than {MAX_PATCHES} releases")]
    TooManyPatches {
        /// The major.
        major: u64,
        /// The minor.
        minor: u64,
    },
    /// Other runs took every patch tried.
    #[error("no free patch in {major}.{minor} after {MAX_CLAIMS} attempts")]
    NoFreePatch {
        /// The major.
        major: u64,
        /// The minor.
        minor: u64,
    },
    /// The bucket failed.
    #[error(transparent)]
    Bucket(#[from] BucketError),
    /// The forge could not say how two commits relate.
    #[error("comparing {ancestor} with {descendant} failed")]
    History {
        /// The older commit.
        ancestor: String,
        /// The newer one.
        descendant: String,
        /// Why.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync + 'static>,
    },
}

/// Why nothing was published: this runtime is the newest release already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum AlreadyReleased {
    /// The same derivation: nothing was built.
    SameDerivation,
    /// The same archive digest.
    SameDigest,
    /// The same archive, compressed to other bytes.
    SameArchive,
    /// Another run released the same archive first.
    ReleasedByAnotherRun,
}

/// What [`Publisher::plan`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// The newest release of the line is this runtime.
    Released {
        /// That release.
        version: Version,
        /// How it is known.
        reason: AlreadyReleased,
    },
    /// Build it: it would be released as `version`.
    Build {
        /// The version it would take.
        version: Version,
        /// The newest release of the line, if any.
        newest: Option<RuntimeRelease>,
    },
}

/// What [`Publisher::publish`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Published {
    /// Nothing: this runtime is released already.
    Released {
        /// That release.
        version: Version,
        /// How it is known.
        reason: AlreadyReleased,
    },
    /// It released it.
    Created {
        /// The new release.
        version: Version,
    },
}

/// What a release is made from, besides its bundle.
#[derive(Debug, Clone)]
pub struct ReleaseSource {
    /// The commit on `main` being released.
    pub sha: SourceSha,
    /// `packages/teammate`'s version.
    pub package: PackageVersion,
    /// `.#macro-agent-runtime`'s derivation.
    pub drv: DrvPath,
    /// The template contract of the checkout.
    pub contract: Sha256Hex,
}

/// Publishes releases over the bucket and `main`'s history.
pub struct Publisher<Bucket, History> {
    bucket: Bucket,
    history: History,
}

impl<Bucket: ReleaseBucket, History: SourceHistory> Publisher<Bucket, History> {
    /// A publisher over these ports.
    pub fn new(bucket: Bucket, history: History) -> Self {
        Self { bucket, history }
    }

    /// What this runtime needs, before it is built: nothing when the
    /// newest release of its line has its derivation; otherwise the
    /// version a build would be released as.
    #[tracing::instrument(
        name = "teammate_runtime.publish.plan",
        skip_all,
        fields(source = %source.sha, line = %line(&source.package), plan = tracing::field::Empty),
        err
    )]
    pub async fn plan(&self, source: &ReleaseSource) -> Result<Plan, PublishError> {
        if !self.descends(&source.sha, "main").await? {
            return Err(PublishError::NotOnMain(source.sha.clone()));
        }
        self.check_contract(source).await?;
        let newest = self.newest(&source.package).await?;
        let plan = match newest {
            Some(newest) => {
                self.check_follows(source, &newest).await?;
                if newest.drv_path() == source.drv.as_str() {
                    Plan::Released {
                        version: newest.version().clone(),
                        reason: AlreadyReleased::SameDerivation,
                    }
                } else {
                    Plan::Build {
                        version: next_patch(newest.version()),
                        newest: Some(newest),
                    }
                }
            }
            None => Plan::Build {
                version: source.package.version().clone(),
                newest: None,
            },
        };
        tracing::Span::current().record(
            "plan",
            match &plan {
                Plan::Released { .. } => "released",
                Plan::Build { .. } => "build",
            },
        );
        Ok(plan)
    }

    /// Release `bundle`, built from `source`, as the line's next patch,
    /// unless the newest release has the same archive.
    #[tracing::instrument(
        name = "teammate_runtime.publish",
        skip_all,
        fields(source = %source.sha, line = %line(&source.package), version = tracing::field::Empty, outcome = tracing::field::Empty, claims = tracing::field::Empty),
        err
    )]
    pub async fn publish(
        &self,
        source: &ReleaseSource,
        bundle: &BuiltBundle,
    ) -> Result<Published, PublishError> {
        let span = tracing::Span::current();
        check_bundle(source, bundle)?;
        let (mut version, newest) = match self.plan(source).await? {
            Plan::Released { version, reason } => {
                span.record("version", tracing::field::display(&version));
                span.record("outcome", <&str>::from(reason));
                return Ok(Published::Released { version, reason });
            }
            Plan::Build { version, newest } => (version, newest),
        };
        if let Some(newest) = &newest {
            let reason = if newest.digest() == bundle.manifest.digest.as_str() {
                Some(AlreadyReleased::SameDigest)
            } else if self
                .bucket
                .same_archive(&source_sha_of(newest)?, &bundle.tar)
                .await?
            {
                Some(AlreadyReleased::SameArchive)
            } else {
                None
            };
            if let Some(reason) = reason {
                span.record("version", tracing::field::display(newest.version()));
                span.record("outcome", <&str>::from(reason));
                return Ok(Published::Released {
                    version: newest.version().clone(),
                    reason,
                });
            }
        }
        self.publish_bundle(source, bundle).await?;
        let contract = PinnedContract {
            major: version.major,
            template_contract: source.contract.clone(),
        };
        for claim in 0..MAX_CLAIMS {
            span.record("claims", claim + 1);
            let record = record_of(source, bundle, &version);
            // The first release of a major pins its contract, just before
            // the release itself, so a failed run pins nothing.
            if self
                .bucket
                .create(
                    &contract_key(contract.major),
                    ObjectBody::Bytes(contract.to_bytes()),
                )
                .await?
                == Created::Exists
            {
                self.require_contract(source).await?;
            }
            let key = release_key(&version);
            if self
                .bucket
                .create(&key, ObjectBody::Bytes(record.to_bytes()))
                .await?
                == Created::Created
            {
                span.record("version", tracing::field::display(&version));
                span.record("outcome", "created");
                return Ok(Published::Created { version });
            }
            // Another run took this patch first.
            let claimed = self
                .bucket
                .release(&version)
                .await?
                .ok_or_else(|| PublishError::Unreadable(key.clone()))?;
            if claimed.digest() == bundle.manifest.digest.as_str() {
                let reason = AlreadyReleased::ReleasedByAnotherRun;
                span.record("version", tracing::field::display(&version));
                span.record("outcome", <&str>::from(reason));
                return Ok(Published::Released { version, reason });
            }
            self.check_follows(source, &claimed).await?;
            tracing::info!(%version, "another run took this patch; trying the next");
            version = next_patch(&version);
        }
        Err(PublishError::NoFreePatch {
            major: version.major,
            minor: version.minor,
        })
    }

    /// Publish the bundle under its commit; a key already there must hold
    /// the same bytes.
    async fn publish_bundle(
        &self,
        source: &ReleaseSource,
        bundle: &BuiltBundle,
    ) -> Result<(), PublishError> {
        let archive = bundle_key(&source.sha, "runtime.tar.zst");
        if self
            .bucket
            .create(&archive, ObjectBody::File(bundle.archive.clone()))
            .await?
            == Created::Exists
        {
            match self.bucket.digest(&archive).await? {
                Some(digest) if digest == bundle.manifest.digest => {}
                Some(_) => return Err(PublishError::Conflicting(archive)),
                None => return Err(PublishError::Unreadable(archive)),
            }
        }
        let manifest = bundle_key(&source.sha, "manifest.json");
        if self
            .bucket
            .create(&manifest, ObjectBody::Bytes(bundle.manifest_bytes.clone()))
            .await?
            == Created::Exists
        {
            match self.bucket.read(&manifest).await? {
                Some(bytes) if bytes == bundle.manifest_bytes => {}
                Some(_) => return Err(PublishError::Conflicting(manifest)),
                None => return Err(PublishError::Unreadable(manifest)),
            }
        }
        Ok(())
    }

    /// Refuse a contract other than the one the major was first released
    /// with; none pinned yet is fine.
    async fn check_contract(&self, source: &ReleaseSource) -> Result<(), PublishError> {
        let major = source.package.version().major;
        match self.bucket.contract(major).await? {
            Some(pinned) if pinned.template_contract != source.contract => {
                Err(PublishError::ContractChanged { major })
            }
            _ => Ok(()),
        }
    }

    /// The contract exists (its create found it): it must be readable and
    /// match. Unlike [`Self::check_contract`], an unreadable one is never
    /// "none pinned".
    async fn require_contract(&self, source: &ReleaseSource) -> Result<(), PublishError> {
        let major = source.package.version().major;
        let pinned = self
            .bucket
            .contract(major)
            .await?
            .ok_or_else(|| PublishError::Unreadable(contract_key(major)))?;
        if pinned.template_contract == source.contract {
            Ok(())
        } else {
            Err(PublishError::ContractChanged { major })
        }
    }

    /// The commit follows `release`'s in `main`'s history.
    async fn check_follows(
        &self,
        source: &ReleaseSource,
        release: &RuntimeRelease,
    ) -> Result<(), PublishError> {
        let released_from = source_sha_of(release)?;
        if self.descends(&released_from, source.sha.as_str()).await? {
            Ok(())
        } else {
            Err(PublishError::OlderThanRelease {
                commit: source.sha.clone(),
                released_from: released_from.to_string(),
                version: release.version().clone(),
            })
        }
    }

    async fn descends(&self, ancestor: &SourceSha, descendant: &str) -> Result<bool, PublishError> {
        self.history
            .descends(ancestor, descendant)
            .await
            .map_err(|source| PublishError::History {
                ancestor: ancestor.to_string(),
                descendant: descendant.to_owned(),
                source,
            })
    }

    /// The newest release of the package version's line. Patches are
    /// contiguous from its first: gallop up, then bisect.
    async fn newest(
        &self,
        package: &PackageVersion,
    ) -> Result<Option<RuntimeRelease>, PublishError> {
        let first = package.version().patch;
        let Some(mut newest) = self.bucket.release(&package.patch(first)).await? else {
            return Ok(None);
        };
        let (mut low, mut step) = (first, 1u64);
        while let Some(release) = self.bucket.release(&package.patch(low + step)).await? {
            low += step;
            newest = release;
            step *= 2;
            if step > MAX_PATCHES {
                return Err(PublishError::TooManyPatches {
                    major: package.version().major,
                    minor: package.version().minor,
                });
            }
        }
        let mut high = low + step;
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            match self.bucket.release(&package.patch(middle)).await? {
                Some(release) => {
                    low = middle;
                    newest = release;
                }
                None => high = middle,
            }
        }
        Ok(Some(newest))
    }
}

fn line(package: &PackageVersion) -> String {
    format!("{}.{}", package.version().major, package.version().minor)
}

fn next_patch(version: &Version) -> Version {
    Version::new(version.major, version.minor, version.patch + 1)
}

fn source_sha_of(release: &RuntimeRelease) -> Result<SourceSha, PublishError> {
    SourceSha::try_from(release.source_sha().to_owned())
        .map_err(|_| PublishError::Unreadable(release_key(release.version())))
}

/// The bundle is this commit's and this package version's.
fn check_bundle(source: &ReleaseSource, bundle: &BuiltBundle) -> Result<(), PublishError> {
    if bundle.manifest.version != source.sha {
        return Err(PublishError::WrongBundle {
            what: "commit",
            found: bundle.manifest.version.to_string(),
            expected: source.sha.to_string(),
        });
    }
    let package = source.package.version().to_string();
    if bundle.manifest.teammate_version != package {
        return Err(PublishError::WrongBundle {
            what: "@macro-inc/teammate version",
            found: bundle.manifest.teammate_version.clone(),
            expected: package,
        });
    }
    Ok(())
}

/// `version`'s record for `bundle`.
fn record_of(source: &ReleaseSource, bundle: &BuiltBundle, version: &Version) -> ReleaseRecord {
    let manifest = &bundle.manifest;
    ReleaseRecord {
        digest: manifest.digest.clone(),
        drv_path: source.drv.clone(),
        major: version.major,
        muppet_api: manifest.muppet_api,
        packages: ReleasePackages {
            muppet: manifest.muppet_version.clone(),
            observability: manifest.observability_version.clone(),
            sdk: manifest.sdk_version.clone(),
            teammate: manifest.teammate_version.clone(),
        },
        source_sha: source.sha.clone(),
        template_contract: source.contract.clone(),
        version: version.clone(),
    }
}
