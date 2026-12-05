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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumIter)]
#[serde(rename_all = "camelCase")]
pub enum GuestRuntimeOutcome {
    /// The requested digest is running and the agent is ready.
    Applied,
    /// Refused before anything was replaced.
    Refused,
    /// The previous runtime came back ready.
    RolledBack,
    /// The previous runtime was selected but failed readiness.
    RollbackFailed,
    /// The agent could not be drained or fenced in time: nothing changed.
    Busy,
    /// The repository's head failed the bundle's revision checks: nothing changed.
    Incompatible,
}
