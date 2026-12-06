//! A runtime bundle and what an update of one reports. The harness requests
//! updates (`hosted_runtimes`, which re-exports these); the guest applies them.

use serde::{Deserialize, Serialize};
use url::Url;

/// The request and its presigned, short-lived download URL. Its `Debug`
/// leaves the URL out. Deserializing checks nothing: check
/// [`RuntimeBundle::well_formed`] (and [`RuntimeBundle::valid`] against the
/// deployment's origin) before acting on one.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct RuntimeBundle {
    /// The release version: the source commit (40 hex digits).
    pub version: String,
    /// The bundle's SHA-256 (64 hex digits).
    pub digest: String,
    /// The presigned download URL.
    pub url: String,
}

impl std::fmt::Debug for RuntimeBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeBundle")
            .field("version", &self.version)
            .field("digest", &self.digest)
            .finish_non_exhaustive()
    }
}

/// Where this deployment's runtime bundles download from: the bucket's
/// origin (`https://<bucket>.s3.<region>.amazonaws.com`), or for a path-style
/// endpoint, the origin and the bucket's path. A computer's enrollment names
/// the same one (`Deployment::runtime_bucket_url`), and its updater accepts
/// nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleOrigin(Url);

/// An origin bundles cannot be downloaded from.
#[derive(Debug, thiserror::Error)]
#[error("a runtime bundle origin is an http(s) host and an optional path, nothing else")]
pub struct InvalidBundleOrigin;

impl BundleOrigin {
    /// `url` as an origin: `https` (or `http`, which only a local stack's
    /// LocalStack uses), a host, no credentials, query or fragment.
    pub fn new(url: Url) -> Result<Self, InvalidBundleOrigin> {
        let usable = matches!(url.scheme(), "https" | "http")
            && url.host_str().is_some_and(|host| !host.is_empty())
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none();
        usable.then_some(Self(url)).ok_or(InvalidBundleOrigin)
    }

    /// `version`'s bundle path below this origin.
    fn bundle_path(&self, version: &str) -> String {
        format!(
            "{}/agent-runtime-bundles/{version}/runtime.tar.zst",
            self.0.path().trim_end_matches('/')
        )
    }
}

impl RuntimeBundle {
    /// The request's own format, before it is recorded: storage and the
    /// guest's parser need nothing more. Where it downloads from is
    /// [`Self::valid`]'s check, made before the request runs.
    pub fn well_formed(&self) -> bool {
        let hex = |value: &str, len| {
            value.len() == len
                && value
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        };
        if !hex(&self.version, 40) || !hex(&self.digest, 64) || self.url.len() > 8192 {
            return false;
        }
        let Ok(url) = Url::parse(&self.url) else {
            return false;
        };
        let suffix = format!("/agent-runtime-bundles/{}/runtime.tar.zst", self.version);
        url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.path().ends_with(&suffix)
            && url.query_pairs().any(|(key, _)| key == "X-Amz-Signature")
    }

    /// Well formed, and a presigned download of this version's bundle from
    /// `origin` exactly: its scheme, host, port and bucket path.
    pub fn valid(&self, origin: &BundleOrigin) -> bool {
        if !self.well_formed() {
            return false;
        }
        let Ok(url) = Url::parse(&self.url) else {
            return false;
        };
        url.scheme() == origin.0.scheme()
            && url.host_str() == origin.0.host_str()
            && url.port() == origin.0.port()
            && url.path() == origin.bundle_path(&self.version)
    }
}

/// A step of the guest's runtime transaction.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumString, strum::AsRefStr,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "camelCase")]
pub enum RuntimePhase {
    /// Downloading the bundle.
    Download,
    /// Checking its digest.
    Digest,
    /// Unpacking it.
    Extract,
    /// Waiting for the agent to drain.
    DrainWait,
    /// Selecting the new runtime.
    Switch,
    /// Restarting the agent and waiting for it to be ready.
    RestartReady,
    /// Selecting the previous runtime again.
    Rollback,
}

/// What the guest reported while an update ran, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "progress",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RuntimeUpdateProgress {
    /// The runtime the update replaces: a bundle version, or `image`.
    Replacing {
        /// That runtime.
        from: String,
    },
    /// The fence is up: the agent takes no new work until it restarts.
    Fenced {},
    /// The agent's service restart on the new runtime began.
    Restarted {},
}

/// How the guest's runtime transaction ended. The harness's own outcomes
/// (`hosted_runtimes`' `RuntimeUpdateOutcome`) add what only it decides,
/// such as an update that ran out of time.
/// Variants without fields are empty struct ones, so a stray field is
/// refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(GuestRuntimeOutcomeKind),
    doc = "A [`GuestRuntimeOutcome`] without its fields.",
    derive(strum::EnumIter)
)]
pub enum GuestRuntimeOutcome {
    /// The requested digest is running and the agent is ready.
    Applied {},
    /// Refused before anything was replaced.
    Refused {
        /// Why.
        reason: RuntimeRefusal,
    },
    /// The previous runtime came back ready.
    RolledBack {},
    /// The previous runtime was selected but failed readiness.
    RollbackFailed {},
    /// The agent could not be drained or fenced in time: nothing changed.
    Busy {},
    /// The repository's head failed the bundle's revision checks: nothing changed.
    Incompatible {},
}

/// Why the guest refused a runtime install or update. Nothing was replaced:
/// the computer runs what it ran, and the same request may succeed once the
/// cause is gone. Its string form is what spans and storage record.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    strum::EnumString,
    strum::AsRefStr,
    strum::IntoStaticStr,
    strum::EnumIter,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum RuntimeRefusal {
    /// The request is not [`RuntimeBundle::well_formed`].
    MalformedRequest,
    /// The computer has no usable record of the bundle origin its
    /// enrollment named, so it downloads from none.
    NoBundleOrigin,
    /// The URL is not the requested version's bundle in this computer's
    /// runtime bucket ([`RuntimeBundle::valid`]).
    NotFromBundleOrigin,
    /// The runtime lock could not be taken (an error, not another
    /// transaction holding it: that is busy).
    LockUnavailable,
    /// An update, but no runtime is installed: install one instead.
    NotInstalled,
    /// The selection names no bundle version.
    UnreadableSelection,
    /// An install, but another runtime is installed: update it instead.
    AlreadyInstalled,
    /// An install, but the agent is running: update its runtime instead.
    AgentRunning,
    /// The version is already staged or selected with another digest.
    StagedWithAnotherDigest,
    /// No staging directory could be made for the bundle.
    StageUnavailable,
    /// The bundle could not be downloaded.
    DownloadFailed,
    /// The download's SHA-256 is not the requested digest.
    DigestMismatch,
    /// The archive could not be decompressed or unpacked.
    ArchiveUnreadable,
    /// The archive unpacks past the size limit.
    ArchiveTooLarge,
    /// The archive has an entry a runtime may not have.
    ArchiveEntryRefused,
    /// The extraction did not run to its end.
    ExtractFailed,
    /// The unpacked bundle could not be moved into place.
    BundleNotInstalled,
    /// The selected runtime has no identity to check receipts against.
    SelectedRuntimeUnidentified,
    /// The agent is not running.
    AgentInactive,
    /// The agent's `HEAD` names no commit the guest can resolve.
    LiveRevisionUnresolved,
    /// The revision the agent booted could not be read.
    BootRevisionInvalid,
    /// The agent's work tree differs from the revision it booted, or that
    /// revision is not a commit.
    LiveBehaviorDiffersFromHead,
    /// The running agent has no readiness receipt for its invocation,
    /// runtime and revision.
    NoReadinessReceipt,
    /// The agent's last good revision could not be read.
    LastGoodRevisionUnreadable,
    /// The transaction's journal could not be written.
    JournalNotWritten,
    /// The fence could not be raised.
    FenceNotRaised,
    /// The agent's behavior changed while it drained.
    BehaviorChangedWhileDraining,
    /// The agent's invocation or readiness changed while it drained.
    BaselineChangedWhileDraining,
    /// The new runtime could not be selected.
    NotSelected,
    /// The new runtime did not become ready. Reported only when the guest
    /// can't tell the switch happened; otherwise the update rolls back.
    CandidateNotReady,
    /// The journal could not be cleared once the new runtime was ready.
    /// Reported only as [`Self::CandidateNotReady`] is.
    JournalNotCleared,
}
