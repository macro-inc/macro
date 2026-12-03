//! An Autodesk Fusion account's hubs, projects, folders and the latest
//! version of each file in them, read once for a reviewed import, and the
//! download of one version's bytes.

use std::collections::BTreeMap;

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod test;

/// The most bytes one file's download may hold. A version whose stored size
/// says more is refused before anything is fetched; one that says nothing is
/// cut off while it streams.
pub const MAX_DOWNLOAD_BYTES: u64 = 100 * 1024 * 1024;

/// Autodesk's API origin, which every APS request is built on unless a
/// host overrides it.
pub const DEFAULT_API_BASE: &str = "https://developer.api.autodesk.com";

/// The base every APS request URL is built on: Autodesk's API in production,
/// or a stand-in a host names (a local vendor mock). It is also the one
/// origin a signed download may be fetched from over plain `http`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiBase(url::Url);

impl ApiBase {
    /// Accept an absolute `http` or `https` URL with a host, no credentials,
    /// no query and no fragment. A path is kept as a prefix of every request.
    pub fn parse(raw: &str) -> Result<Self, FusionError> {
        let invalid = || FusionError::Decode("the APS base is not a plain http(s) URL");
        let url = url::Url::parse(raw).map_err(|_| invalid())?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid());
        }
        Ok(Self(url))
    }

    /// The base a host's override names, else Autodesk's API.
    pub fn from_override(raw: Option<&str>) -> Result<Self, FusionError> {
        Self::parse(raw.unwrap_or(DEFAULT_API_BASE))
    }

    /// The URL of `segments` under the base, each percent-encoded as one
    /// path segment (a `/` or `?` inside one stays inside it).
    pub fn endpoint(&self, segments: &[&str]) -> url::Url {
        let mut url = self.0.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        url
    }

    /// Whether `url` has exactly the base's origin (scheme, host and port).
    fn same_origin(&self, url: &url::Url) -> bool {
        url.origin() == self.0.origin()
    }
}

/// A hub, project or folder, by its APS id. Hub and project ids are short
/// (`a.…`, `b.…`) and could repeat across the two kinds, so each kind keeps
/// its own key space; a folder's id is a URN of its own.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum NodeId {
    /// A hub (`/project/v1/hubs`).
    Hub(String),
    /// A project in a hub.
    Project(String),
    /// A folder in a project (a top folder or one inside it).
    Folder(String),
}

impl NodeId {
    /// The node's key, unique across kinds: `hub:<id>`, `project:<id>`, or
    /// the folder's URN as it is.
    pub fn key(&self) -> String {
        match self {
            Self::Hub(id) => format!("hub:{id}"),
            Self::Project(id) => format!("project:{id}"),
            Self::Folder(id) => id.clone(),
        }
    }
}

/// One node of the tree that becomes a Macro folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// The node.
    pub id: NodeId,
    /// The node it sits in; `None` for a hub.
    pub parent: Option<NodeId>,
    /// Its name in Fusion.
    pub name: String,
}

/// Where a version's bytes are stored in Autodesk's Object Storage Service,
/// from its storage URN `urn:adsk.objects:os.object:<bucketKey>/<objectKey>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageObject {
    /// The bucket key, which holds no `/`.
    pub bucket: String,
    /// The object key, which may hold `/`.
    pub object: String,
}

/// The prefix of every OSS storage URN.
const STORAGE_URN: &str = "urn:adsk.objects:os.object:";

impl StorageObject {
    /// Parse a version's storage URN. `None` for anything else, including
    /// an empty bucket or object key.
    pub fn parse(urn: &str) -> Option<Self> {
        let (bucket, object) = urn.strip_prefix(STORAGE_URN)?.split_once('/')?;
        (!bucket.is_empty() && !object.is_empty()).then(|| Self {
            bucket: bucket.to_owned(),
            object: object.to_owned(),
        })
    }
}

/// One file (an APS item) and its latest version (its tip).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FusionFile {
    /// The item's lineage URN, the same for every version: the file's
    /// identity across imports.
    pub item_id: String,
    /// The node it sits in: its folder, or its project when it sits in the
    /// project's root folder.
    pub folder: NodeId,
    /// The tip version's URN.
    pub version_id: String,
    /// The tip version's number, when given.
    pub version_number: Option<u32>,
    /// The version's name (its display name, else its name).
    pub name: String,
    /// The file extension, lowercased, without a dot: the version's
    /// `fileType`, else its stored object's extension, else `f3d` for a
    /// Fusion design, else its name's extension. `None` when none says.
    pub file_type: Option<String>,
    /// The stored size in bytes, when given.
    pub size: Option<u64>,
    /// Where its bytes are stored; `None` for a version with no stored file
    /// of its own (a Fusion drawing, for one).
    pub storage: Option<StorageObject>,
}

/// Everything an import plans from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    /// Hubs, projects and folders, each after the node it sits in.
    pub folders: Vec<Folder>,
    /// Every file's latest version, in folder order.
    pub files: Vec<FusionFile>,
    /// What was skipped while reading, with a reason. Ids and counts only,
    /// never names.
    pub warnings: Vec<String>,
}

/// Nodes and files read so far, for planning progress.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadProgress {
    /// Hubs, projects and folders read.
    pub folders: usize,
    /// Files read.
    pub files: usize,
}

/// Reading or downloading failed. Nothing partial is returned. No variant
/// holds provider text or a URL, so `Display` and `Debug` are safe to record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FusionError {
    /// The user has no Autodesk connection that gives API access.
    #[error("Autodesk is not connected")]
    NotConnected,
    /// Autodesk no longer accepts the connection's token (401); the user
    /// must connect again.
    #[error("The Autodesk connection must be signed in to again")]
    NeedsReauth,
    /// Autodesk refused a read (403).
    #[error("Autodesk refused this read")]
    Forbidden,
    /// Autodesk does not have what was asked for (404).
    #[error("Autodesk could not find something the import read")]
    NotFound,
    /// Autodesk kept answering 429 after every retry.
    #[error("Autodesk is rate limiting this connection; try again later")]
    RateLimited,
    /// Autodesk (or the proxy in front of it) kept failing with a server
    /// error after every retry.
    #[error("Autodesk is unavailable ({status}); try again later")]
    Unavailable {
        /// The last HTTP status.
        status: u16,
    },
    /// Autodesk refused a read for another reason.
    #[error("Autodesk refused a read ({status})")]
    Upstream {
        /// HTTP status.
        status: u16,
    },
    /// The file's version has no stored file to download.
    #[error("This Fusion file has no stored file to download")]
    NoStorage,
    /// The file is larger than [`MAX_DOWNLOAD_BYTES`].
    #[error("This Fusion file is larger than {} MiB", MAX_DOWNLOAD_BYTES / (1024 * 1024))]
    TooLarge,
    /// An answer that does not match Autodesk's documented shape, or a
    /// repeated page. The text is fixed, never quoted from the answer.
    #[error("Invalid Autodesk response: {0}")]
    Decode(&'static str),
    /// The connection lookup, the call through it or the signed download
    /// failed or timed out. The cause is dropped: it can carry a URL.
    #[error("Autodesk could not be reached")]
    Transport,
}

/// A signed URL a download answer gave, for a credential-free GET. It is a
/// bearer secret: `Debug` never shows it and nothing logs it. Only `https`
/// URLs are accepted, and plain `http` only on exactly the APS base's
/// origin (a local vendor mock), as Macro Connect's own connector decides.
#[derive(Clone, PartialEq, Eq)]
pub struct SignedUrl(url::Url);

impl SignedUrl {
    /// Accept an absolute URL with a host and no credentials, over `https`,
    /// or over `http` on `base`'s origin.
    pub fn parse(raw: &str, base: &ApiBase) -> Result<Self, FusionError> {
        let url = url::Url::parse(raw)
            .map_err(|_| FusionError::Decode("a signed download URL is not a URL"))?;
        let scheme = match url.scheme() {
            "https" => true,
            "http" => base.same_origin(&url),
            _ => false,
        };
        if !scheme
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(FusionError::Decode(
                "a signed download URL is not a plain https URL",
            ));
        }
        Ok(Self(url))
    }

    /// The URL, to request. Never log it.
    pub fn expose(&self) -> &url::Url {
        &self.0
    }

    /// Any URL, for an adapter's own tests against a local `http` server.
    #[doc(hidden)]
    pub fn unchecked_for_tests(url: url::Url) -> Self {
        Self(url)
    }
}

impl std::fmt::Debug for SignedUrl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SignedUrl(<redacted>)")
    }
}

/// What `signeds3download` answered, decoded but not yet trusted. Its URLs
/// are bearer secrets, so `Debug` shows only the chunk ranges.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct SignedDownloadAnswer {
    /// `complete`, `fallback` or `chunked`.
    pub status: String,
    /// The URL, for `complete` and `fallback`.
    #[serde(default)]
    pub url: Option<String>,
    /// The chunk URLs for `chunked`, keyed `<start>-<end>` (inclusive byte
    /// offsets).
    #[serde(default)]
    pub urls: Option<BTreeMap<String, String>>,
    /// The object's size in bytes, when given.
    #[serde(default)]
    pub size: Option<u64>,
}

impl std::fmt::Debug for SignedDownloadAnswer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SignedDownloadAnswer")
            .field("status", &self.status)
            .field("url", &self.url.as_ref().map(|_| "<redacted>"))
            .field(
                "urls",
                &self
                    .urls
                    .as_ref()
                    .map(|urls| urls.keys().collect::<Vec<_>>()),
            )
            .field("size", &self.size)
            .finish()
    }
}

/// One signed URL to fetch, and how many bytes it must bring when the
/// answer says (a chunk's range, or a whole object's `size`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPart {
    /// What to fetch.
    pub url: SignedUrl,
    /// The exact length its body must have, when known.
    pub len: Option<u64>,
}

impl std::fmt::Display for SignedDownloadAnswer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "signeds3download ({})", self.status)
    }
}

/// The URLs to fetch for one download, in byte order, from its answer.
/// Refuses an object `size` says is over `limit` before anything is
/// fetched, an unknown status, a missing URL, and chunks that do not cover
/// the object from byte 0 without gaps or overlaps. Each part carries the
/// length its body must have, so a short body is caught.
pub fn download_parts(
    answer: &SignedDownloadAnswer,
    limit: u64,
    base: &ApiBase,
) -> Result<Vec<DownloadPart>, FusionError> {
    if answer.size.is_some_and(|size| size > limit) {
        return Err(FusionError::TooLarge);
    }
    match answer.status.as_str() {
        "complete" | "fallback" => {
            let url = answer
                .url
                .as_deref()
                .ok_or(FusionError::Decode("a download answer has no url"))?;
            Ok(vec![DownloadPart {
                url: SignedUrl::parse(url, base)?,
                len: answer.size,
            }])
        }
        "chunked" => {
            let urls = answer
                .urls
                .as_ref()
                .filter(|urls| !urls.is_empty())
                .ok_or(FusionError::Decode("a chunked download answer has no urls"))?;
            let mut chunks = urls
                .iter()
                .map(|(range, url)| Ok((chunk_range(range)?, url.as_str())))
                .collect::<Result<Vec<_>, FusionError>>()?;
            chunks.sort_by_key(|((start, _), _)| *start);
            let mut next = 0;
            let mut parts = Vec::with_capacity(chunks.len());
            for ((start, end), url) in chunks {
                if start != next || end < start {
                    return Err(FusionError::Decode(
                        "a chunked download answer's ranges do not join up",
                    ));
                }
                next = end
                    .checked_add(1)
                    .ok_or(FusionError::Decode("a chunk range is too large"))?;
                parts.push(DownloadPart {
                    url: SignedUrl::parse(url, base)?,
                    len: Some(next - start),
                });
            }
            if next > limit {
                return Err(FusionError::TooLarge);
            }
            if answer.size.is_some_and(|size| size != next) {
                return Err(FusionError::Decode(
                    "a chunked download answer's ranges do not match its size",
                ));
            }
            Ok(parts)
        }
        _ => Err(FusionError::Decode(
            "a download answer has an unknown status",
        )),
    }
}

/// A chunk key `<start>-<end>`.
fn chunk_range(range: &str) -> Result<(u64, u64), FusionError> {
    let invalid = || FusionError::Decode("a chunk range is not <start>-<end>");
    let (start, end) = range.split_once('-').ok_or_else(invalid)?;
    let number = |part: &str| {
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse::<u64>().ok())
            .flatten()
            .ok_or_else(invalid)
    };
    Ok((number(start)?, number(end)?))
}

/// Fetches a signed URL with a plain HTTP client: no Autodesk credentials,
/// no redirects, only what [`SignedUrl`] accepted. Object-safe so the reader holds it without a
/// type parameter.
#[async_trait]
pub trait SignedDownload: Send + Sync + 'static {
    /// The body of `url`, refusing with [`FusionError::TooLarge`] once more
    /// than `limit` bytes arrive.
    async fn fetch(&self, url: &SignedUrl, limit: u64) -> Result<Vec<u8>, FusionError>;
}

/// Whether the connection the tree was read through is still the user's
/// counted Autodesk connection. Object-safe, so it can travel with the read
/// to just before staging.
#[async_trait]
pub trait ConnectionCheck: Send + Sync {
    /// `NotConnected` when the connection is gone or turned off.
    async fn still_current(&self) -> Result<(), FusionError>;
}

/// A tree read, with the check that its connection still stands.
pub struct Read {
    /// What was read.
    pub inventory: Inventory,
    /// Run it right before anything read is staged.
    pub connection: Box<dyn ConnectionCheck>,
}

/// Reads a user's connected Autodesk account. Object-safe so the durable
/// import engine can hold it without a type parameter.
#[async_trait]
pub trait FusionConnections: Send + Sync + 'static {
    /// Whether the user has an Autodesk connection to read through. Calls
    /// nothing on Autodesk.
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, FusionError>;
    /// Read every hub, project, folder and file's latest version, reporting
    /// counts as pages arrive, with the check to run before staging.
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Read, FusionError>;
    /// The bytes of `file`'s version, at most [`MAX_DOWNLOAD_BYTES`].
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &FusionFile,
    ) -> Result<Vec<u8>, FusionError>;
}
