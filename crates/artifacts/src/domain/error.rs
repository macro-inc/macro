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
    /// A program asked for what only a person in Macro decides or uses: a
    /// page's credential, consent to a page, or a rail pin.
    #[error("only a person in Macro can do this, not an agent's program or an artifact's page")]
    PersonOnly,
    /// Only the artifact's link lets the person in, and they are outside its
    /// owner's organization: they get the visitor's view, shared reads only,
    /// and nothing runs as them.
    #[error(
        "only this artifact's link lets you in, so the page can't act as you; ask its owner to share it with you"
    )]
    LinkOnly,
    /// Too many credentials for one artifact and viewer in a short time.
    #[error("too many requests; try again in {retry_after_seconds} seconds")]
    RateLimited {
        /// How long until the next one is allowed.
        retry_after_seconds: u64,
    },
    /// The person's rail is full.
    #[error("the rail holds at most {0} artifacts; unpin one first")]
    TooManyPins(usize),
    /// A dependency failed.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}
