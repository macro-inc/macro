//! Drive v3 reads through the user's connected Google Drive API.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use http::{Method, StatusCode};
use import_tracker_core::model::{ForbiddenReason, TrackerError};
use import_tracker_outbound::connection::{Connections, Session, import_job};
use integrations_core::served::Actor;
use integrations_core::service::ApiConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use tracing::Instrument;

use import_drive_core::{
    DriveConnections, DriveError, ExportFormat, FileId, Inventory, Item, ItemKind, ReadProgress,
};

mod wire;
use wire::*;

#[cfg(test)]
mod test;

/// Google Drive's catalog app. Where the connector serves it, it is part of
/// the connector's `google` provider, whose MCP servers include `drive`.
const DRIVE_APP: &str = "google_drive";
/// Drive's API host. Only this host is ever called.
const API: &str = "https://www.googleapis.com";
/// Largest page `files.list` serves.
const PAGE: &str = "1000";
/// The fields a listing asks for. Nothing else is requested.
const LIST_FIELDS: &str = "nextPageToken,incompleteSearch,files(id,name,mimeType,parents,size,createdTime,modifiedTime,capabilities/canDownload)";
/// The fields read again right before an item's bytes are.
const CURRENT_FIELDS: &str = "size,trashed,capabilities/canDownload";
/// How many times a listing starts over from its first page when Google
/// rejects a paging token or says a page is incomplete.
const LISTING_RESTARTS: usize = 2;
/// Spacing between requests on one account: at most 20 a second. Drive
/// charges quota units (325,000 per user per project per minute; a media
/// download or an export costs 200), so this stays well inside the per-user
/// budget even when every request is a download, and leaves room for the
/// user's other Drive apps.
const INTERVAL: Duration = Duration::from_millis(50);

/// Every request an import may issue. Paths are fixed; callers supply only a
/// paging token and ids Drive already listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriveRead {
    /// My Drive's root folder id.
    Root,
    /// One page of every non-trashed item the user can see.
    Files,
    /// A Google-native item's export.
    Export {
        /// The item.
        file: FileId,
        /// The format.
        format: ExportFormat,
    },
    /// An uploaded file's bytes.
    Download {
        /// The file.
        file: FileId,
    },
    /// An item's current size and download capability.
    Current {
        /// The item.
        file: FileId,
    },
}

impl DriveRead {
    /// The request URL, with `page_token` as an encoded query value.
    pub fn url(&self, page_token: Option<&str>) -> Result<String, DriveError> {
        let invalid = |_| DriveError::Decode("invalid Drive URL");
        let mut url = url::Url::parse(API).map_err(invalid)?;
        let mut query: Vec<(&str, &str)> = Vec::new();
        match self {
            Self::Root => {
                url.set_path("/drive/v3/files/root");
                query.push(("fields", "id"));
            }
            Self::Files => {
                url.set_path("/drive/v3/files");
                query.push(("q", "trashed=false"));
                query.push(("spaces", "drive"));
                query.push(("corpora", "user"));
                query.push(("pageSize", PAGE));
                query.push(("fields", LIST_FIELDS));
            }
            Self::Export { file, format } => {
                url.set_path(&format!("/drive/v3/files/{}/export", file.as_str()));
                query.push(("mimeType", format.mime_type()));
            }
            Self::Download { file } => {
                url.set_path(&format!("/drive/v3/files/{}", file.as_str()));
                query.push(("alt", "media"));
            }
            Self::Current { file } => {
                url.set_path(&format!("/drive/v3/files/{}", file.as_str()));
                query.push(("fields", CURRENT_FIELDS));
            }
        }
        if let Some(token) = page_token {
            query.push(("pageToken", token));
        }
        url.query_pairs_mut().extend_pairs(query);
        Ok(url.into())
    }

    /// The media type the read asks Drive for.
    fn accept(&self) -> &'static str {
        match self {
            Self::Root | Self::Files | Self::Current { .. } => "application/json",
            Self::Export { format, .. } => format.mime_type(),
            Self::Download { .. } => "*/*",
        }
    }
}

/// Map the shared transport's failure to a typed, text-free Drive error.
fn map_error(error: TrackerError) -> DriveError {
    match error {
        TrackerError::NotConnected => DriveError::NotConnected,
        TrackerError::Forbidden { status: 401, .. } => DriveError::AccessLost,
        TrackerError::Forbidden { reason, .. } => match reason {
            ForbiddenReason::MissingScopes => DriveError::MissingScope,
            ForbiddenReason::TooLarge => DriveError::ExportTooLarge,
            ForbiddenReason::RateLimited => DriveError::RateLimited,
            ForbiddenReason::ProjectQuota => DriveError::ProjectQuota,
            // ClickUp's and Attio's refusals; Google never gives them.
            ForbiddenReason::AccessRevoked => DriveError::AccessLost,
            ForbiddenReason::WorkspaceNotAuthorized
            | ForbiddenReason::Billing
            | ForbiddenReason::Other => DriveError::AccessDenied,
        },
        TrackerError::InvalidValue { page_token, .. } => DriveError::InvalidValue { page_token },
        TrackerError::Upstream { status, .. } => match StatusCode::from_u16(status) {
            Ok(StatusCode::NOT_FOUND) => DriveError::NotFound,
            Ok(StatusCode::TOO_MANY_REQUESTS) => DriveError::RateLimited,
            Ok(status) if status.is_server_error() => DriveError::Unavailable,
            _ => DriveError::Upstream { status },
        },
        TrackerError::Decode(_) => DriveError::Decode("Google Drive sent an unreadable answer"),
        TrackerError::Transport(report) => DriveError::Transport(report),
    }
}

/// Opens users' Drives through their Google Drive connections that give API
/// access.
pub struct DriveApi<S>(Connections<S>);

impl<S: ApiConnectionsService> DriveApi<S> {
    /// One request budget per user is shared by concurrent imports.
    pub fn new(service: Arc<S>) -> Self {
        Self::with_interval(service, INTERVAL)
    }

    fn with_interval(service: Arc<S>, interval: Duration) -> Self {
        Self(Connections::google(service, DRIVE_APP, interval))
    }

    /// The user's Drive session. A connection that cannot download file
    /// contents is not connected: a plan through it could
    /// be approved but never copy a file.
    async fn session(
        &self,
        user: &MacroUserIdStr<'static>,
        actor: Actor,
    ) -> Result<Session<S>, DriveError> {
        let session = self.0.open(user, actor).await.map_err(map_error)?;
        if !session.downloads_bytes() {
            return Err(DriveError::NotConnected);
        }
        Ok(session)
    }
}

#[async_trait]
impl<S: ApiConnectionsService> DriveConnections for DriveApi<S> {
    #[tracing::instrument(name = "import.drive.connected", skip_all, err)]
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, DriveError> {
        match self.session(user, Actor::User).await {
            Ok(_) => Ok(true),
            Err(DriveError::NotConnected) => Ok(false),
            Err(error) => Err(error),
        }
    }

    #[tracing::instrument(
        name = "import.drive.read",
        skip_all,
        fields(items, outside_my_drive, warnings),
        err
    )]
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Inventory, DriveError> {
        let session = self.session(user, import_job(job)).await?;
        let root: WireRoot = get(&session, &DriveRead::Root, None)
            .instrument(tracing::info_span!("import.drive.read.root"))
            .await?;
        let root = FileId::try_from(root.id)?;

        let files_span = tracing::info_span!(
            "import.drive.read.files",
            pages = tracing::field::Empty,
            restarts = tracing::field::Empty
        );
        let mut paging = Paging::default();
        let listed = list_files(&session, progress, &mut paging)
            .instrument(files_span.clone())
            .await;
        files_span.record("pages", paging.pages);
        files_span.record("restarts", paging.restarts);
        let (listed, warnings) = listed?;

        let total = listed.len();
        let items = my_drive(&root, listed);
        let outside_my_drive = total - items.len();
        let span = tracing::Span::current();
        span.record("items", items.len());
        span.record("outside_my_drive", outside_my_drive);
        span.record("warnings", warnings.len());
        Ok(Inventory {
            root,
            items,
            outside_my_drive,
            warnings,
        })
    }

    #[tracing::instrument(name = "import.drive.export", skip_all, fields(format = format.as_ref(), bytes), err)]
    async fn export(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        file: &FileId,
        format: ExportFormat,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError> {
        let session = self.session(user, import_job(job)).await?;
        let now = current(&session, file).await?;
        if now.trashed {
            return Err(DriveError::Trashed);
        }
        if !now.can_download() {
            return Err(DriveError::Restricted);
        }
        let read = DriveRead::Export {
            file: file.clone(),
            format,
        };
        let bytes = fetch(&session, &read, limit)
            .await?
            .ok_or(DriveError::ExportTooLarge)?;
        tracing::Span::current().record("bytes", bytes.len());
        Ok(bytes)
    }

    #[tracing::instrument(name = "import.drive.download", skip_all, fields(bytes), err)]
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        file: &FileId,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError> {
        let session = self.session(user, import_job(job)).await?;
        let now = current(&session, file).await?;
        if now.trashed {
            return Err(DriveError::Trashed);
        }
        if !now.can_download() {
            return Err(DriveError::Restricted);
        }
        match now.size()? {
            None => return Err(DriveError::SizeUnknown),
            Some(size) if size > limit => return Err(DriveError::TooLarge { limit }),
            Some(_) => {}
        }
        // It can still have grown since: the body is read only up to the limit.
        let bytes = fetch(&session, &DriveRead::Download { file: file.clone() }, limit)
            .await?
            .ok_or(DriveError::TooLarge { limit })?;
        tracing::Span::current().record("bytes", bytes.len());
        Ok(bytes)
    }
}

/// Pages read and fresh starts taken by one listing.
#[derive(Debug, Default)]
struct Paging {
    pages: usize,
    restarts: usize,
}

/// Every item the account sees, from the first page to the last. A paging
/// token Google rejects, or a page Google marks incomplete, starts the
/// listing over from the first page (a bounded number of times), dropping
/// what earlier pages gave.
async fn list_files<S: ApiConnectionsService>(
    session: &Session<S>,
    progress: &(dyn Fn(ReadProgress) + Send + Sync),
    paging: &mut Paging,
) -> Result<(Vec<Item>, Vec<String>), DriveError> {
    'listing: loop {
        let mut listed = Vec::new();
        let mut warnings = Vec::new();
        let mut token: Option<String> = None;
        let mut seen = HashSet::new();
        loop {
            let page: WirePage = match get(session, &DriveRead::Files, token.as_deref()).await {
                Ok(page) => page,
                // Only a continuation's refused value is its paging token,
                // unless Google says it is something else.
                Err(DriveError::InvalidValue { page_token })
                    if token.is_some() && page_token != Some(false) =>
                {
                    if paging.restarts == LISTING_RESTARTS {
                        return Err(DriveError::ListingIncomplete);
                    }
                    paging.restarts += 1;
                    continue 'listing;
                }
                Err(error) => return Err(error),
            };
            paging.pages += 1;
            if page.incomplete_search {
                if paging.restarts < LISTING_RESTARTS {
                    paging.restarts += 1;
                    continue 'listing;
                }
                return Err(DriveError::ListingIncomplete);
            }
            for file in page.files {
                match item(file) {
                    Ok(item) => listed.push(item),
                    Err(_) => warnings
                        .push("Skipped a Google Drive item Drive described incompletely.".into()),
                }
            }
            progress(ReadProgress {
                items: listed.len() + warnings.len(),
            });
            match page.next_page_token.filter(|next| !next.is_empty()) {
                None => return Ok((listed, warnings)),
                Some(next) if !seen.insert(next.clone()) => {
                    return Err(DriveError::Decode("Google Drive paging token repeated"));
                }
                Some(next) => token = Some(next),
            }
        }
    }
}

/// An item's current size and whether the user may download it, read right
/// before its bytes.
async fn current<S: ApiConnectionsService>(
    session: &Session<S>,
    file: &FileId,
) -> Result<WireCurrent, DriveError> {
    get(session, &DriveRead::Current { file: file.clone() }, None).await
}

async fn get<S: ApiConnectionsService, T: DeserializeOwned>(
    session: &Session<S>,
    read: &DriveRead,
    page_token: Option<&str>,
) -> Result<T, DriveError> {
    let value = session
        .read(Method::GET, &read.url(page_token)?, None)
        .await
        .map_err(map_error)?;
    // serde's message quotes what it could not read, so it is not kept.
    serde_json::from_value(value)
        .map_err(|_| DriveError::Decode("Google Drive sent an answer of an unexpected shape"))
}

/// The read's body, or `None` when it is longer than `limit` bytes (it is
/// then not read to the end).
async fn fetch<S: ApiConnectionsService>(
    session: &Session<S>,
    read: &DriveRead,
    limit: u64,
) -> Result<Option<Vec<u8>>, DriveError> {
    let download = session
        .read_bytes(&read.url(None)?, read.accept(), limit)
        .await
        .map_err(map_error)?;
    Ok((!download.over_limit).then_some(download.bytes))
}

/// Drive's int64 decimal string.
fn size(size: Option<&str>) -> Result<Option<u64>, DriveError> {
    size.map(|size| {
        size.parse::<u64>()
            .map_err(|_| DriveError::Decode("a Drive file size is not a number"))
    })
    .transpose()
}

fn item(file: WireFile) -> Result<Item, DriveError> {
    let size = size(file.size.as_deref())?;
    let can_download = file
        .capabilities
        .is_some_and(|capabilities| capabilities.can_download == Some(true));
    Ok(Item {
        id: FileId::try_from(file.id)?,
        kind: ItemKind::from_mime_type(&file.mime_type),
        name: file.name,
        mime_type: file.mime_type,
        // Drive gives an item at most one parent since 2020.
        parent: file
            .parents
            .into_iter()
            .next()
            .map(FileId::try_from)
            .transpose()?,
        size,
        can_download,
        created: file.created_time,
        modified: file.modified_time,
    })
}

/// The items reachable from `root`, breadth first, siblings by name then id,
/// with the root's children given no parent.
fn my_drive(root: &FileId, listed: Vec<Item>) -> Vec<Item> {
    let mut children: HashMap<FileId, Vec<Item>> = HashMap::new();
    for item in listed {
        if let Some(parent) = item.parent.clone() {
            children.entry(parent).or_default().push(item);
        }
    }
    for siblings in children.values_mut() {
        siblings.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    }
    let mut items = Vec::new();
    let mut queue = VecDeque::from([root.clone()]);
    while let Some(folder) = queue.pop_front() {
        for mut item in children.remove(&folder).unwrap_or_default() {
            if item.kind == ItemKind::Folder {
                queue.push_back(item.id.clone());
            }
            if &folder == root {
                item.parent = None;
            }
            items.push(item);
        }
    }
    items
}
