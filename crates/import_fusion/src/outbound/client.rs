//! APS Data Management v2 reads through the user's connected Autodesk
//! account (Macro Connect's `autodesk` app, whose proxy forwards to the APS
//! base), and the download of a version's bytes from the signed URLs OSS
//! hands out.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use connectors::ApiConnectionsService;
use http::{Method, StatusCode};
use import_tracker::domain::model::TrackerError;
use import_tracker::outbound::connection::{Connections, RateLimitHeaders, Session};
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use tracing::Instrument;

use crate::domain::{
    ApiBase, ConnectionCheck, Folder, FusionConnections, FusionError, FusionFile, Inventory,
    MAX_DOWNLOAD_BYTES, NodeId, Read, ReadProgress, SignedDownload, SignedDownloadAnswer,
    StorageObject, download_parts,
};

mod wire;
use wire::{Document, Kind, Resource};

#[cfg(test)]
mod test;

/// Autodesk's catalog app.
const AUTODESK_APP: &str = "autodesk";
/// Entries asked for per folder contents page, under the endpoint's
/// documented `page[limit]` maximum of 200, so each answer (with its
/// `included` versions) stays small.
const CONTENTS_PAGE: u32 = 50;
/// How long a signed download URL stays valid: long enough to fetch every
/// chunk of a file at the cap, short enough not to outlive the import.
const SIGNED_URL_MINUTES: u32 = 10;
/// Spacing between requests on one user's connection: 4 a second (240 a
/// minute). APS limits Data Management and OSS reads per endpoint per minute
/// (<https://aps.autodesk.com/en/docs/data/v2/developers_guide/rate-limiting/>);
/// a 429 carries `Retry-After`, which the shared transport waits out.
const INTERVAL: Duration = Duration::from_millis(250);
/// APS rate-limit windows are a minute long, so a 429 never holds an account
/// longer than that.
const MAX_HOLD: Duration = Duration::from_secs(60);

/// Every request a read or download issues. Paths are fixed here and built
/// on the APS base, each id percent-encoded as one segment; callers supply
/// only ids, a page number, or a next link already checked to stay on the
/// base's projects listing.
#[derive(Debug, Clone, Copy)]
enum FusionRead<'a> {
    /// `GET /project/v1/hubs`.
    Hubs,
    /// `GET /project/v1/hubs/{hub}/projects`, or a page its `links.next`
    /// named.
    Projects {
        hub: &'a str,
        next: Option<&'a url::Url>,
    },
    /// `GET /project/v1/hubs/{hub}/projects/{project}/topFolders`.
    TopFolders { hub: &'a str, project: &'a str },
    /// `GET /data/v1/projects/{project}/folders/{folder}/contents`, one page.
    Contents {
        project: &'a str,
        folder: &'a str,
        page: u32,
    },
    /// `GET /oss/v2/buckets/{bucket}/objects/{object}/signeds3download`,
    /// the object key one segment however many `/` it holds.
    SignedDownload { storage: &'a StorageObject },
}

impl FusionRead<'_> {
    /// What the read is, for spans.
    fn name(&self) -> &'static str {
        match self {
            Self::Hubs => "hubs",
            Self::Projects { .. } => "projects",
            Self::TopFolders { .. } => "top folders",
            Self::Contents { .. } => "folder contents",
            Self::SignedDownload { .. } => "signed download",
        }
    }

    /// The fixed text a malformed answer fails with.
    fn unexpected_shape(&self) -> &'static str {
        match self {
            Self::Hubs => "Autodesk's hubs answer has an unexpected shape",
            Self::Projects { .. } => "Autodesk's projects answer has an unexpected shape",
            Self::TopFolders { .. } => "Autodesk's top folders answer has an unexpected shape",
            Self::Contents { .. } => "Autodesk's folder contents answer has an unexpected shape",
            Self::SignedDownload { .. } => {
                "Autodesk's signed download answer has an unexpected shape"
            }
        }
    }

    /// The request URL on `base`.
    fn url(&self, base: &ApiBase) -> url::Url {
        match self {
            Self::Hubs => base.endpoint(&["project", "v1", "hubs"]),
            Self::Projects {
                next: Some(next), ..
            } => (*next).clone(),
            Self::Projects { hub, next: None } => {
                base.endpoint(&["project", "v1", "hubs", hub, "projects"])
            }
            Self::TopFolders { hub, project } => base.endpoint(&[
                "project",
                "v1",
                "hubs",
                hub,
                "projects",
                project,
                "topFolders",
            ]),
            Self::Contents {
                project,
                folder,
                page,
            } => {
                let mut url = base.endpoint(&[
                    "data", "v1", "projects", project, "folders", folder, "contents",
                ]);
                url.query_pairs_mut()
                    .append_pair("page[number]", &page.to_string())
                    .append_pair("page[limit]", &CONTENTS_PAGE.to_string());
                url
            }
            Self::SignedDownload { storage } => {
                let mut url = base.endpoint(&[
                    "oss",
                    "v2",
                    "buckets",
                    &storage.bucket,
                    "objects",
                    &storage.object,
                    "signeds3download",
                ]);
                url.query_pairs_mut()
                    .append_pair("minutesExpiration", &SIGNED_URL_MINUTES.to_string());
                url
            }
        }
    }
}

/// Map the shared transport's failure, keeping no provider text: 401 means
/// the grant must be renewed, a 429 or server error that outlasts the
/// transport's retries is a rate limit or an outage.
fn map_error(error: TrackerError) -> FusionError {
    match error {
        TrackerError::NotConnected => FusionError::NotConnected,
        TrackerError::Forbidden { status, .. } if status == StatusCode::UNAUTHORIZED.as_u16() => {
            FusionError::NeedsReauth
        }
        TrackerError::Forbidden { .. } => FusionError::Forbidden,
        TrackerError::Upstream { status, .. } if status == StatusCode::NOT_FOUND.as_u16() => {
            FusionError::NotFound
        }
        TrackerError::Upstream { status, .. }
            if status == StatusCode::TOO_MANY_REQUESTS.as_u16() =>
        {
            FusionError::RateLimited
        }
        TrackerError::Upstream { status, .. } if status >= 500 => {
            FusionError::Unavailable { status }
        }
        TrackerError::Upstream { status, .. } => FusionError::Upstream { status },
        TrackerError::Decode(_) => FusionError::Decode("an Autodesk answer is not JSON"),
        TrackerError::Transport(_) => FusionError::Transport,
    }
}

/// Opens Fusion reads through users' Autodesk connections.
pub struct FusionApi<S> {
    connections: Arc<Connections<S>>,
    base: ApiBase,
    download: Arc<dyn SignedDownload>,
}

impl<S: ApiConnectionsService> FusionApi<S> {
    /// Requests go to `base`; signed URLs are fetched through `download`.
    /// One request budget per user is shared by concurrent imports.
    pub fn new(service: Arc<S>, base: ApiBase, download: Arc<dyn SignedDownload>) -> Self {
        Self::with_interval(service, base, download, INTERVAL)
    }

    fn with_interval(
        service: Arc<S>,
        base: ApiBase,
        download: Arc<dyn SignedDownload>,
        interval: Duration,
    ) -> Self {
        let connections = Connections::new(service, AUTODESK_APP, interval)
            .with_rate_limit_headers(RateLimitHeaders::RetryAfterOnly)
            .with_max_hold(MAX_HOLD);
        Self {
            connections: Arc::new(connections),
            base,
            download,
        }
    }
}

#[async_trait]
impl<S: ApiConnectionsService> FusionConnections for FusionApi<S> {
    #[tracing::instrument(name = "import.fusion.connected", skip_all, err)]
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, FusionError> {
        match self.connections.open(user).await {
            Ok(_) => Ok(true),
            Err(TrackerError::NotConnected) => Ok(false),
            Err(error) => Err(map_error(error)),
        }
    }

    #[tracing::instrument(
        name = "import.fusion.read",
        skip_all,
        fields(
            hubs = tracing::field::Empty,
            folders = tracing::field::Empty,
            files = tracing::field::Empty,
            warnings = tracing::field::Empty,
        ),
        err
    )]
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Read, FusionError> {
        // Macro Connect's handles name no vendor credential, so an account
        // switch through Connect cannot be told apart; the check before
        // staging is only that the connection still resolves.
        let session = self.connections.open(user).await.map_err(map_error)?;
        let mut walk = Walk {
            session,
            base: &self.base,
            inventory: Inventory::default(),
            folders_seen: HashSet::new(),
            progress,
        };

        let hubs: Document = walk.request(FusionRead::Hubs).await?;
        let mut hub_count: usize = 0;
        for hub in hubs.data.iter().filter(|hub| hub.kind == Kind::Hubs) {
            let Some(name) = walk.nameless(hub, "hub") else {
                continue;
            };
            hub_count += 1;
            walk.add_folder(NodeId::Hub(hub.id.clone()), None, name);
            walk.hub(&hub.id).await?;
        }

        let span = tracing::Span::current();
        span.record("hubs", hub_count);
        span.record("folders", walk.inventory.folders.len());
        span.record("files", walk.inventory.files.len());
        span.record("warnings", walk.inventory.warnings.len());
        Ok(Read {
            inventory: walk.inventory,
            connection: Box::new(StillConnected {
                connections: self.connections.clone(),
                user: user.clone(),
            }),
        })
    }

    #[tracing::instrument(
        name = "import.fusion.download",
        skip_all,
        fields(parts = tracing::field::Empty, bytes = tracing::field::Empty),
        err
    )]
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &FusionFile,
    ) -> Result<Vec<u8>, FusionError> {
        let storage = file.storage.as_ref().ok_or(FusionError::NoStorage)?;
        if file.size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES) {
            return Err(FusionError::TooLarge);
        }

        let session = self.connections.open(user).await.map_err(map_error)?;
        let answer: SignedDownloadAnswer =
            request(&session, &self.base, FusionRead::SignedDownload { storage }).await?;
        let parts = download_parts(&answer, MAX_DOWNLOAD_BYTES, &self.base)?;
        let span = tracing::Span::current();
        span.record("parts", parts.len());

        // Each part may hold only what the earlier parts left of the cap,
        // and must bring exactly the bytes its answer promised: a short body
        // would import as a truncated file.
        let mut bytes = Vec::new();
        for part in &parts {
            let remaining = MAX_DOWNLOAD_BYTES.saturating_sub(byte_count(&bytes));
            let body = self.download.fetch(&part.url, remaining).await?;
            if byte_count(&body) > remaining {
                return Err(FusionError::TooLarge);
            }
            if part.len.is_some_and(|len| len != byte_count(&body)) {
                return Err(FusionError::Decode(
                    "a downloaded part's length does not match its answer",
                ));
            }
            bytes.extend_from_slice(&body);
        }

        span.record("bytes", bytes.len());
        Ok(bytes)
    }
}

/// A byte count as the cap's type.
fn byte_count(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX)
}

/// Send one fixed read through the shared paced, retried transport and
/// decode its answer.
async fn request<S: ApiConnectionsService, T: DeserializeOwned>(
    session: &Session<S>,
    base: &ApiBase,
    read: FusionRead<'_>,
) -> Result<T, FusionError> {
    let url = read.url(base);
    let value = session
        .read(Method::GET, url.as_str(), None)
        .instrument(tracing::info_span!(
            "import.fusion.request",
            read = read.name()
        ))
        .await
        .map_err(map_error)?;
    wire::decode(read.unexpected_shape(), value)
}

/// The check that a read's Autodesk connection still resolves.
struct StillConnected<S> {
    connections: Arc<Connections<S>>,
    user: MacroUserIdStr<'static>,
}

#[async_trait]
impl<S: ApiConnectionsService> ConnectionCheck for StillConnected<S> {
    #[tracing::instrument(name = "import.fusion.connection_check", skip_all, err)]
    async fn still_current(&self) -> Result<(), FusionError> {
        self.connections
            .open(&self.user)
            .await
            .map(|_| ())
            .map_err(map_error)
    }
}

/// One tree read through one connection.
struct Walk<'a, S> {
    session: Session<S>,
    base: &'a ApiBase,
    inventory: Inventory,
    /// Every folder URN entered, so a folder listed twice (a loop) fails the
    /// read instead of walking forever.
    folders_seen: HashSet<String>,
    progress: &'a (dyn Fn(ReadProgress) + Send + Sync),
}

impl<S: ApiConnectionsService> Walk<'_, S> {
    async fn request(&self, read: FusionRead<'_>) -> Result<Document, FusionError> {
        request(&self.session, self.base, read).await
    }

    fn add_folder(&mut self, id: NodeId, parent: Option<NodeId>, name: &str) {
        self.inventory.folders.push(Folder {
            id,
            parent,
            name: name.to_owned(),
        });
    }

    /// The node's name, or `None` with a warning naming its id.
    fn nameless<'r>(&mut self, node: &'r Resource, kind: &str) -> Option<&'r str> {
        let name = node.name();
        if name.is_none() {
            self.inventory.warnings.push(format!(
                "Fusion {kind} {} was skipped: it has no name.",
                node.id
            ));
        }
        name
    }

    fn report(&self) {
        (self.progress)(ReadProgress {
            folders: self.inventory.folders.len(),
            files: self.inventory.files.len(),
        });
    }

    /// A hub's projects, every page of them, then each project's tree.
    async fn hub(&mut self, hub: &str) -> Result<(), FusionError> {
        let mut projects = Vec::new();
        let mut seen = HashSet::new();
        let mut links_followed = HashSet::new();
        let mut next: Option<url::Url> = None;
        loop {
            let read = FusionRead::Projects {
                hub,
                next: next.as_ref(),
            };
            links_followed.insert(read.url(self.base).to_string());
            let page = self.request(read).await?;
            wire::check_page(
                &page,
                &seen,
                "Autodesk's projects answer repeated a page already read",
            )?;
            for project in page
                .data
                .iter()
                .filter(|entry| entry.kind == Kind::Projects)
            {
                if !seen.insert(project.id.clone()) {
                    continue;
                }
                let Some(name) = self.nameless(project, "project") else {
                    continue;
                };
                self.add_folder(
                    NodeId::Project(project.id.clone()),
                    Some(NodeId::Hub(hub.to_owned())),
                    name,
                );
                projects.push((project.id.clone(), project.root_folder().map(str::to_owned)));
            }
            self.report();

            let Some(link) = page.links.next else {
                break;
            };
            let url = wire::next_projects_page(&link.href, self.base)?;
            if links_followed.contains(url.as_str()) {
                return Err(FusionError::Decode(
                    "Autodesk's projects answer links to a page already read",
                ));
            }
            next = Some(url);
        }

        for (project, root) in &projects {
            let top: Document = self
                .request(FusionRead::TopFolders { hub, project })
                .await?;
            for folder in top
                .data
                .iter()
                .filter(|entry| entry.kind == Kind::Folders && !entry.hidden())
            {
                let Some(name) = self.nameless(folder, "folder") else {
                    continue;
                };
                let node = wire::top_node(project, root.as_deref(), &folder.id);
                self.tree(
                    project,
                    folder.id.clone(),
                    name.to_owned(),
                    node,
                    NodeId::Project(project.clone()),
                )
                .await?;
            }
        }
        Ok(())
    }

    /// A top folder and everything under it, in pre-order: each folder, then
    /// its files, then each subfolder's tree in the order listed. `node` is
    /// what the top folder becomes: the project itself when it is the
    /// project's root (already added, so what is in it sits in the project),
    /// else a folder of its own in `parent`.
    async fn tree(
        &mut self,
        project: &str,
        top: String,
        name: String,
        node: NodeId,
        parent: NodeId,
    ) -> Result<(), FusionError> {
        let mut stack = vec![(top, name, node, parent)];
        while let Some((folder, name, node, parent)) = stack.pop() {
            if !self.folders_seen.insert(folder.clone()) {
                return Err(FusionError::Decode(
                    "Autodesk listed a folder twice in one tree",
                ));
            }
            if matches!(node, NodeId::Folder(_)) {
                self.add_folder(node.clone(), Some(parent), &name);
            }
            let subfolders = self.contents(project, &folder, &node).await?;
            // Pushed in reverse so they come off the stack in listed order.
            stack.extend(subfolders.into_iter().rev().map(|(id, name)| {
                let sub = NodeId::Folder(id.clone());
                (id, name, sub, node.clone())
            }));
        }
        Ok(())
    }

    /// Every page of one folder's contents: its visible files are added as
    /// sitting in `node`, its visible subfolders returned in listed order.
    async fn contents(
        &mut self,
        project: &str,
        folder: &str,
        node: &NodeId,
    ) -> Result<Vec<(String, String)>, FusionError> {
        let mut subfolders = Vec::new();
        let mut seen = HashSet::new();
        let mut page: u32 = 0;
        loop {
            let contents = self
                .request(FusionRead::Contents {
                    project,
                    folder,
                    page,
                })
                .await?;
            wire::check_page(
                &contents,
                &seen,
                "Autodesk's folder contents answer repeated a page already read",
            )?;
            for entry in &contents.data {
                if !seen.insert(entry.id.clone()) || entry.hidden() {
                    continue;
                }
                match entry.kind {
                    Kind::Folders => {
                        if let Some(name) = self.nameless(entry, "folder") {
                            subfolders.push((entry.id.clone(), name.to_owned()));
                        }
                    }
                    Kind::Items => {
                        let file = wire::latest_file(
                            entry,
                            &contents.included,
                            node,
                            &mut self.inventory.warnings,
                        );
                        self.inventory.files.extend(file);
                    }
                    Kind::Hubs | Kind::Projects | Kind::Versions | Kind::Other => {}
                }
            }
            self.report();

            if contents.links.next.is_none() {
                return Ok(subfolders);
            }
            page = page.checked_add(1).ok_or(FusionError::Decode(
                "Autodesk's folder contents answer has too many pages",
            ))?;
        }
    }
}
