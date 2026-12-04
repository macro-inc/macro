//! What an artifact use case can refuse or fail with.

use crate::domain::models::VersionNumber;

/// An artifact use case's failure.
#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    /// The document does not exist, is not an artifact, or the caller may
    /// not know it exists.
    #[error("artifact not found")]
    NotFound,
    /// The version does not exist.
    #[error("version {0} not found")]
    VersionNotFound(VersionNumber),
    /// The scene is not in the version.
    #[error("scene {0:?} not found")]
    SceneNotFound(String),
    /// The save is malformed.
    #[error("{0}")]
    InvalidPage(String),
    /// A reused file is not stored for this artifact.
    #[error("{0} names content this artifact does not store; send its bytes")]
    UnknownContent(String),
    /// The save was based on a version that is no longer current.
    #[error("version {current} is current, not {base}; read it and save again")]
    StaleBase {
        /// The version the save was based on.
        base: VersionNumber,
        /// The version that is current now.
        current: VersionNumber,
    },
    /// The declaration names something a later phase adds.
    #[error("{0} are not available yet")]
    NotYetSupported(&'static str),
    /// No person is acting: a team bot, an internal caller or nobody.
    #[error("only a person, or a bot acting for one, can save an artifact")]
    NoActingUser,
    /// Artifacts are not turned on for this person.
    #[error("artifacts are not available")]
    NotEnabled,
    /// The content token is missing, expired, or for something else.
    #[error("the content link expired or is not valid")]
    InvalidToken,
    /// A dependency failed.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}
