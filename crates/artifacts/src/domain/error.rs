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
    /// The artifact keeps no database of its own.
    #[error("this artifact keeps no database")]
    NoDatabase,
    /// The artifact's own database refused or failed a change; answered as
    /// the database's own routes answer it.
    #[error(transparent)]
    Database(#[from] databases::domain::models::DatabaseError),
    /// A request other than a save is malformed.
    #[error("{0}")]
    InvalidRequest(String),
    /// Too many requests for this artifact from this viewer or address.
    #[error("too many requests; try again shortly")]
    TooManyRequests,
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
    /// The person's Home shows as many artifacts as it holds.
    #[error("Home shows at most {0} artifacts; remove one first")]
    TooManyHomeWidgets(usize),
    /// Only the artifact's recorded owner, a person signed in to the app,
    /// shares data through it.
    #[error("only the artifact's owner can share data through it")]
    NotArtifactOwner,
    /// Sharing a read needs Owner on the database it reads.
    #[error("only the database's owner can share its rows")]
    DatabaseNotOwned,
    /// The saved query cannot be read, or its database viewed, by the person
    /// asking, or it reads no database.
    #[error("the saved query is not available")]
    QueryUnavailable,
    /// The current version declares another query under this name than the
    /// one being approved.
    #[error("the artifact now declares a different query for {0:?}; review it again")]
    DeclarationChanged(String),
    /// The read is declared and waits for its owner's approval.
    #[error("{name:?} waits for its owner's approval")]
    SharedReadWaiting {
        /// The read.
        name: String,
        /// Who must approve it, by name; `None` when a team owns the
        /// artifact, so nobody can.
        owner: Option<String>,
    },
    /// The saved query's answer is over the most a shared read stores
    /// (`MAX_ANSWER_BYTES`).
    #[error(
        "the saved query's answer is {bytes} bytes, more than a shared read holds ({limit} bytes); narrow the query"
    )]
    SharedReadTooLarge {
        /// How many bytes the answer is as JSON.
        bytes: usize,
        /// The most a shared read holds.
        limit: usize,
    },
    /// No live approval serves this name and the current version does not
    /// declare it.
    #[error("{0:?} is not shared")]
    SharedReadNotShared(String),
    /// The refresh is declared and waits for its owner's approval.
    #[error("{name:?} waits for its owner's approval")]
    RefreshWaiting {
        /// The refresh.
        name: String,
        /// Who must approve it, by name; `None` when a team owns the
        /// artifact, so nobody can.
        owner: Option<String>,
    },
    /// No live approval serves this name and the current version does not
    /// declare it.
    #[error("{0:?} is not a refresh this artifact has")]
    RefreshNotDeclared(String),
    /// The refresh is approved but does not run now.
    #[error("{name:?} can't run now: {}", refresh_stop_text(*stop))]
    RefreshStopped {
        /// The refresh.
        name: String,
        /// Why.
        stop: crate::domain::refresh::models::RefreshStop,
    },
    /// The scheduler did not start the run.
    #[error("the routine did not run: {}", run_refusal_text(*.0))]
    RefreshRefused(crate::domain::refresh::models::RunRefusal),
    /// The current version declares another routine or gap under this name
    /// than the one being approved.
    #[error("the artifact now declares a different routine or gap for {0:?}; review it again")]
    RefreshDeclarationChanged(String),
    /// Only the artifact's recorded owner, a person signed in to the app,
    /// lists it in the team gallery: listing shares it with their team.
    #[error("only the artifact's owner can list it in the team gallery")]
    NotGalleryOwner,
    /// The artifact's owner belongs to no team, so it has no gallery.
    #[error("the artifact's owner is not on a team, so there is no gallery to list it in")]
    NoTeam,
    /// Only a routine's owner can let pages run it.
    #[error("only the routine's owner can let pages run it")]
    RoutineNotOwned,
    /// A dependency failed.
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

fn refresh_stop_text(stop: crate::domain::refresh::models::RefreshStop) -> &'static str {
    use crate::domain::refresh::models::RefreshStop;
    match stop {
        RefreshStop::Paused => "its routine is paused",
        RefreshStop::RoutineChanged => {
            "its routine changed since the owner approved it, and waits for their approval again"
        }
        RefreshStop::RoutineUnavailable => "its routine is no longer available",
    }
}

fn run_refusal_text(refusal: crate::domain::refresh::models::RunRefusal) -> &'static str {
    use crate::domain::refresh::models::RunRefusal;
    match refusal {
        RunRefusal::AllowanceExhausted => "its owner's AI allowance is spent",
        RunRefusal::AppsNotConnected => "an app it uses is no longer connected for its owner",
        RunRefusal::Unavailable => "routines are unavailable right now; try again shortly",
    }
}
