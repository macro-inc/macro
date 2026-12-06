//! The `images` area of the teammates control plane (`POST /internal/admin`):
//! the published images (`image_release`) and the one image each family of
//! computers should run (`desired_image`). [`ImagesCommand`] in,
//! [`ImagesOutcome`] out, run by [`ImageAdmin::run`].
//!
//! CI publishes an image's files and digests once it uploaded them. The
//! image convergence pass ([`crate::domain::operator::ImageConvergence`])
//! stages it on every admitting host; once staged it may be set desired,
//! and new computers of the family boot it ([`DesiredImages`]) while the
//! pass converges every running one onto it through image upgrades.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::enrollment::ComputerRole;
use crate::domain::ids::ComputerId;
use crate::domain::image::{GuestImage, NewComputerImages, NewImageError, NewImagesFuture};
use crate::domain::image_upgrade::{ImageFile, ImageFiles, ImageVersion, UpgradeState};
use crate::domain::service::Clock;

#[cfg(test)]
mod test;

/// The most releases [`ImagesCommand::Releases`] lists, newest first.
pub const MAX_LISTED: u16 = 50;
/// The longest `by` (who published or set an image: a workflow run's URL
/// or an operator's name).
pub const MAX_BY_CHARS: usize = 200;

/// Which computers an image is desired for: agent teammates' computers, or
/// everyone else's. The same release may be desired for both.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    strum::AsRefStr,
    strum::Display,
    strum::EnumString,
    strum::EnumIter,
)]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "image_family", rename_all = "snake_case")
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ImageFamily {
    /// Computers without an agent teammate (`macro-box`).
    Regular,
    /// Agent teammates' computers (`macro-box-agent`).
    Agent,
}

impl ImageFamily {
    /// The family of a computer of `role`.
    pub fn of(role: ComputerRole) -> Self {
        match role {
            ComputerRole::Agent => Self::Agent,
            ComputerRole::Person => Self::Regular,
        }
    }
}

/// A commit an image is built from: 40 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceSha(String);

/// Not a full commit SHA.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a full 40-character commit SHA")]
pub struct InvalidSourceSha(pub String);

impl SourceSha {
    /// Check `sha`.
    pub fn try_new(sha: &str) -> Result<Self, InvalidSourceSha> {
        if sha.len() == 40
            && sha
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            Ok(Self(sha.to_owned()))
        } else {
            Err(InvalidSourceSha(sha.to_owned()))
        }
    }

    /// The hex digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SourceSha {
    type Error = InvalidSourceSha;

    fn try_from(sha: String) -> Result<Self, Self::Error> {
        Self::try_new(&sha)
    }
}

impl From<SourceSha> for String {
    fn from(sha: SourceSha) -> Self {
        sha.0
    }
}

/// Who published or set an image: 1 to [`MAX_BY_CHARS`] characters, no
/// control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Actor(String);

/// Not an [`Actor`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`by` is 1 to {MAX_BY_CHARS} characters without control characters")]
pub struct InvalidActor;

impl Actor {
    /// Check `by`.
    pub fn try_new(by: &str) -> Result<Self, InvalidActor> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > MAX_BY_CHARS || by.chars().any(char::is_control) {
            return Err(InvalidActor);
        }
        Ok(Self(by.to_owned()))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::str::FromStr for Actor {
    type Err = InvalidActor;

    fn from_str(by: &str) -> Result<Self, Self::Err> {
        Self::try_new(by)
    }
}

impl TryFrom<String> for Actor {
    type Error = InvalidActor;

    fn try_from(by: String) -> Result<Self, Self::Error> {
        Self::try_new(&by)
    }
}

impl From<Actor> for String {
    fn from(by: Actor) -> Self {
        by.0
    }
}

/// A published image: an immutable version, the commit it is built from and
/// its files. Its files sit in the image bucket at
/// [`image_file_key`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ImageRelease {
    /// The version, e.g. `macro-box-agent/2026-12-04a`.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub version: ImageVersion,
    /// The commit it is built from.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub source_sha: SourceSha,
    /// Its files, by name.
    #[cfg_attr(feature = "schema", schema(value_type = Vec<ImageFile>))]
    pub files: ImageFiles,
    /// Who published it.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub published_by: Actor,
    /// When.
    pub published_at: DateTime<Utc>,
    /// Whether an image upgrade staged it, and its goldens, on every
    /// admitting host: only then may it be desired.
    pub staged: bool,
}

/// A release as published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewImageRelease {
    /// The version.
    pub version: ImageVersion,
    /// The commit.
    pub source_sha: SourceSha,
    /// The files.
    pub files: ImageFiles,
    /// Who publishes it.
    pub published_by: Actor,
}

/// Where one of a release's files sits in the image bucket, zstd-compressed:
/// `firecracker-images/<version>/<sha256>-<name>.zst`, as the image workflow
/// uploads it.
pub fn image_file_key(version: &ImageVersion, file: &ImageFile) -> String {
    format!(
        "firecracker-images/{version}/{}-{}.zst",
        file.sha256.as_str(),
        file.name
    )
}

/// The image a family's computers should run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct DesiredImage {
    /// The family.
    pub family: ImageFamily,
    /// The release.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub version: ImageVersion,
    /// Who set it.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub set_by: Actor,
    /// When.
    pub set_at: DateTime<Utc>,
}

/// How a family's live computers on Firecracker hosts stand against its
/// desired image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convergence {
    /// On the desired image.
    pub converged: u32,
    /// On another image.
    pub drifted: u32,
    /// Of the drifted, those an upgrade may take now, oldest first, at most
    /// the limit asked for: running, awake, and not failed toward this
    /// image within the retry delay.
    pub due: Vec<ComputerId>,
}

/// A family's desired image and how its computers stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct FamilyStatus {
    /// The desired image.
    pub desired: DesiredImage,
    /// Live computers on it.
    pub converged: u32,
    /// Live computers on another image.
    pub drifted: u32,
}

/// The image upgrade under way, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct OpenUpgrade {
    /// The upgrade.
    pub id: Uuid,
    /// The image it rolls out.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub image: ImageVersion,
    /// Where it stands.
    #[cfg_attr(feature = "schema", schema(value_type = String))]
    pub state: UpgradeState,
    /// Its computers.
    pub computers: u32,
    /// Of those, the ones finished with it.
    pub finished: u32,
}

/// One `images` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(ImagesCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ImagesCommand {
    /// Each family's desired image, how its computers stand, and the
    /// upgrade under way. Empty braces, so a stray field is refused.
    Status {},
    /// The newest published releases.
    Releases {},
    /// Publish a release whose files are uploaded. Publishing the same
    /// version with the same files again is a no-op; with other files it
    /// is refused.
    Publish {
        /// The version.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        version: ImageVersion,
        /// The commit it is built from.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        source_sha: SourceSha,
        /// Its three files.
        files: Vec<ImageFile>,
        /// Who publishes it.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        by: Actor,
    },
    /// Make a published release the family's desired image, only while the
    /// desired one is still `expected` (what the operator read; `None`
    /// before one is set).
    SetDesired {
        /// The family.
        family: ImageFamily,
        /// The release.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        version: ImageVersion,
        /// The desired version the operator read.
        #[cfg_attr(feature = "schema", schema(value_type = Option<String>))]
        expected: Option<ImageVersion>,
        /// Who sets it.
        #[cfg_attr(feature = "schema", schema(value_type = String))]
        by: Actor,
    },
}

impl ImagesCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> ImagesCommandKind {
        ImagesCommandKind::from(self)
    }

    /// The version it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Status {} | Self::Releases {} => None,
            Self::Publish { version, .. } | Self::SetDesired { version, .. } => {
                Some(version.to_string())
            }
        }
    }
}

/// What an [`ImagesCommand`] did. Never carries a file's URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum ImagesOutcome {
    /// Each family with a desired image, and the upgrade under way
    /// (`Status`).
    Status {
        /// Families with a desired image.
        families: Vec<FamilyStatus>,
        /// The upgrade under way.
        upgrade: Option<OpenUpgrade>,
    },
    /// The newest releases, newest first (`Releases`).
    Releases {
        /// The releases.
        releases: Vec<ImageRelease>,
    },
    /// The release as stored (`Publish`).
    Published {
        /// The release.
        release: ImageRelease,
    },
    /// The family's desired image as it now is (`SetDesired`).
    Desired {
        /// The desired image.
        desired: DesiredImage,
    },
}

/// Why publishing was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishRefusal {
    /// The version was published or rolled out before with other files.
    VersionReused,
}

/// Why setting the desired image was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetDesiredRefusal {
    /// The version is not published.
    NotPublished,
    /// The version is published but not staged on the hosts yet.
    NotStaged,
    /// The desired image is no longer `expected`: it is this now.
    Changed(Option<ImageVersion>),
}

/// Why an images command failed.
#[derive(Debug, thiserror::Error)]
pub enum ImageAdminError<Err: std::error::Error + Send + Sync + 'static> {
    /// The files are not the three, once each.
    #[error(transparent)]
    Files(#[from] crate::domain::image_upgrade::InvalidImageFiles),
    /// The version was published or rolled out before with other files.
    #[error("{0} was published before with other files; image versions are immutable")]
    VersionReused(ImageVersion),
    /// The version is not published.
    #[error("{0} is not published")]
    NotPublished(ImageVersion),
    /// The version is not staged on the hosts yet.
    #[error("{0} is not staged on the hosts yet: `images releases` says when it is")]
    NotStaged(ImageVersion),
    /// The family's desired image is no longer what the operator read.
    #[error("the desired {family} image changed since it was read: it is now {}", describe(.current))]
    Changed {
        /// The family.
        family: ImageFamily,
        /// Its desired version now.
        current: Option<ImageVersion>,
    },
    /// Storage failed.
    #[error("image storage failed")]
    Storage(#[source] Err),
}

fn describe(version: &Option<ImageVersion>) -> String {
    version
        .as_ref()
        .map_or_else(|| "unset".to_owned(), ToString::to_string)
}

/// Published images and desired images, stored with the computers.
pub trait ImageCatalog: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Record `release`, or answer the one stored under its version when it
    /// has the same files. Refused when its version was published or rolled
    /// out (`image_upgrade`) with other files.
    fn publish(
        &self,
        release: &NewImageRelease,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Result<ImageRelease, PublishRefusal>, Self::Err>> + Send;

    /// A release.
    fn release(
        &self,
        version: &ImageVersion,
    ) -> impl Future<Output = Result<Option<ImageRelease>, Self::Err>> + Send;

    /// The newest `limit` releases, newest first.
    fn releases(
        &self,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<ImageRelease>, Self::Err>> + Send;

    /// Every family's desired image, by family.
    fn desired(&self) -> impl Future<Output = Result<Vec<DesiredImage>, Self::Err>> + Send;

    /// The newest release no upgrade has staged, unless its staging failed
    /// after `retry_after`.
    fn unstaged(
        &self,
        retry_after: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<ImageRelease>, Self::Err>> + Send;

    /// Make `version` the family's desired image while it is `expected`;
    /// only a staged release may be.
    fn set_desired(
        &self,
        family: ImageFamily,
        expected: Option<&ImageVersion>,
        version: &ImageVersion,
        by: &Actor,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Result<DesiredImage, SetDesiredRefusal>, Self::Err>> + Send;

    /// How the family's live computers on Firecracker hosts stand against
    /// `version`, with at most `limit` due ones. A computer whose upgrade to
    /// `version` failed or rolled back after `retry_after` is not due.
    fn convergence(
        &self,
        family: ImageFamily,
        version: &ImageVersion,
        retry_after: DateTime<Utc>,
        limit: u16,
    ) -> impl Future<Output = Result<Convergence, Self::Err>> + Send;

    /// The image upgrade under way, if any.
    fn open_upgrade(&self) -> impl Future<Output = Result<Option<OpenUpgrade>, Self::Err>> + Send;
}

/// Short-lived download URLs of a release's files, for hosts to stage it.
pub trait ImageFileUrls: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// A URL that downloads `file` of `version` ([`image_file_key`]) for
    /// `lifetime`. It grants access: never log it.
    fn file_url(
        &self,
        version: &ImageVersion,
        file: &ImageFile,
        lifetime: std::time::Duration,
    ) -> impl Future<Output = Result<crate::domain::image_upgrade::SourceUrl, Self::Err>> + Send;
}

/// The result of an images command.
pub type ImageAdminResult<T, Err> = Result<T, ImageAdminError<Err>>;

/// The images commands over the image catalog.
pub struct ImageAdmin<Catalog, Time> {
    catalog: Catalog,
    clock: Time,
}

impl<Catalog: ImageCatalog, Time: Clock> ImageAdmin<Catalog, Time> {
    /// The commands over `catalog`.
    pub fn new(catalog: Catalog, clock: Time) -> Self {
        Self { catalog, clock }
    }

    /// Run one command.
    pub async fn run(
        &self,
        command: ImagesCommand,
    ) -> ImageAdminResult<ImagesOutcome, Catalog::Err> {
        let storage = ImageAdminError::Storage;
        match command {
            ImagesCommand::Status {} => {
                let mut families = Vec::new();
                for desired in self.catalog.desired().await.map_err(storage)? {
                    let convergence = self
                        .catalog
                        .convergence(desired.family, &desired.version, self.clock.now(), 0)
                        .await
                        .map_err(storage)?;
                    families.push(FamilyStatus {
                        desired,
                        converged: convergence.converged,
                        drifted: convergence.drifted,
                    });
                }
                Ok(ImagesOutcome::Status {
                    families,
                    upgrade: self.catalog.open_upgrade().await.map_err(storage)?,
                })
            }
            ImagesCommand::Releases {} => Ok(ImagesOutcome::Releases {
                releases: self.catalog.releases(MAX_LISTED).await.map_err(storage)?,
            }),
            ImagesCommand::Publish {
                version,
                source_sha,
                files,
                by,
            } => {
                let release = NewImageRelease {
                    version,
                    source_sha,
                    files: ImageFiles::try_new(files)?,
                    published_by: by,
                };
                match self
                    .catalog
                    .publish(&release, self.clock.now())
                    .await
                    .map_err(storage)?
                {
                    Ok(release) => Ok(ImagesOutcome::Published { release }),
                    Err(PublishRefusal::VersionReused) => {
                        Err(ImageAdminError::VersionReused(release.version))
                    }
                }
            }
            ImagesCommand::SetDesired {
                family,
                version,
                expected,
                by,
            } => match self
                .catalog
                .set_desired(family, expected.as_ref(), &version, &by, self.clock.now())
                .await
                .map_err(storage)?
            {
                Ok(desired) => Ok(ImagesOutcome::Desired { desired }),
                Err(SetDesiredRefusal::NotPublished) => Err(ImageAdminError::NotPublished(version)),
                Err(SetDesiredRefusal::NotStaged) => Err(ImageAdminError::NotStaged(version)),
                Err(SetDesiredRefusal::Changed(current)) => {
                    Err(ImageAdminError::Changed { family, current })
                }
            },
        }
    }
}

/// Each family's desired image, as the image new Firecracker computers
/// boot: a family without one refuses ([`NewImageError::NotSet`]).
pub struct DesiredImages<Catalog>(pub Catalog);

impl<Catalog: ImageCatalog> NewComputerImages for DesiredImages<Catalog> {
    fn image_for(&self, role: ComputerRole) -> NewImagesFuture<'_, GuestImage> {
        Box::pin(async move {
            let family = ImageFamily::of(role);
            self.0
                .desired()
                .await
                .map_err(|error| NewImageError::Unavailable(Box::new(error)))?
                .into_iter()
                .find(|desired| desired.family == family)
                .map(|desired| desired.version.image().clone())
                .ok_or(NewImageError::NotSet(family))
        })
    }

    fn every(&self) -> NewImagesFuture<'_, Vec<GuestImage>> {
        Box::pin(async move {
            Ok(self
                .0
                .desired()
                .await
                .map_err(|error| NewImageError::Unavailable(Box::new(error)))?
                .into_iter()
                .map(|desired| desired.version.image().clone())
                .collect())
        })
    }
}
