//! Drive v3 reads through the user's connected Google Drive API.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use connectors::ApiConnectionsService;
use http::{Method, StatusCode};
use import_tracker::domain::model::{ForbiddenReason, TrackerError};
use import_tracker::outbound::connection::{Connections, Session};
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use tracing::Instrument;

use crate::domain::{
    DriveConnections, DriveError, ExportFormat, FileId, Inventory, Item, ItemKind, ReadProgress,
};

mod wire;
use wire::*;

#[cfg(test)]
mod test;

/// Google Drive's catalog app.
const DRIVE_APP: &str = "google_drive";
/// Drive's API host. Only this host is ever called.
const API: &str = "https://www.googleapis.com";
/// Largest page `files.list` serves.
const PAGE: &str = "1000";
/// The fields a listing asks for. Nothing else is requested.
const LIST_FIELDS: &str = "nextPageToken,files(id,name,mimeType,parents,size,createdTime,modifiedTime,shortcutDetails/targetId)";
/// Longest provider explanation kept in an error.
const MESSAGE_CHARS: usize = 200;
/// Spacing between requests on one account. Drive allows 12,000 queries per
/// minute per user; this stays far below it and leaves room for the user's
/// other Drive apps.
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
}

impl DriveRead {
    /// The request URL, with `page_token` as an encoded query value.
    pub fn url(&self, page_token: Option<&str>) -> Result<String, DriveError> {
        let invalid = |_| DriveError::Decode("invalid Drive URL".into());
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
            Self::Root | Self::Files => "application/json",
            Self::Export { format, .. } => format.mime_type(),
            Self::Download { .. } => "*/*",
        }
    }
}

/// Map the shared transport's failure.
fn map_error(error: TrackerError) -> DriveError {
    match error {
        TrackerError::NotConnected | TrackerError::Forbidden { status: 401, .. } => {
            DriveError::NotConnected
        }
        TrackerError::Forbidden {
            reason: ForbiddenReason::MissingScopes,
            ..
        } => DriveError::MissingScope,
        TrackerError::Forbidden {
            reason: ForbiddenReason::TooLarge,
            ..
        } => DriveError::ExportTooLarge,
        // A refusal the reasons cannot explain; Drive's text is not kept.
        TrackerError::Forbidden { status, .. } => DriveError::Upstream {
            status,
            message: "Google Drive refused this read.".into(),
        },
        TrackerError::Upstream { status, .. }
            if status == StatusCode::TOO_MANY_REQUESTS.as_u16() || status >= 500 =>
        {
            DriveError::Unavailable
        }
        TrackerError::Upstream { status, message } => DriveError::Upstream {
            status,
            message: message.chars().take(MESSAGE_CHARS).collect(),
        },
        TrackerError::Decode(message) => DriveError::Decode(message),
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
        Self(Connections::new(service, DRIVE_APP, interval))
    }

    async fn session(&self, user: &MacroUserIdStr<'static>) -> Result<Session<S>, DriveError> {
        self.0.open(user).await.map_err(map_error)
    }
}

#[async_trait]
impl<S: ApiConnectionsService> DriveConnections for DriveApi<S> {
    #[tracing::instrument(name = "import.drive.connected", skip_all, err)]
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, DriveError> {
        match self.0.open(user).await {
            Ok(_) => Ok(true),
            Err(TrackerError::NotConnected) => Ok(false),
            Err(error) => Err(map_error(error)),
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
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Inventory, DriveError> {
        let session = self.session(user).await?;
        let root: WireRoot = get(&session, &DriveRead::Root, None)
            .instrument(tracing::info_span!("import.drive.read.root"))
            .await?;
        let root = FileId::try_from(root.id)?;

        let mut listed = Vec::new();
        let mut warnings = Vec::new();
        let mut token: Option<String> = None;
        let mut seen = HashSet::new();
        async {
            loop {
                let page: WirePage = get(&session, &DriveRead::Files, token.as_deref()).await?;
                for file in page.files {
                    match item(file) {
                        Ok(item) => listed.push(item),
                        Err(_) => warnings.push(
                            "Skipped a Google Drive item Drive described incompletely.".into(),
                        ),
                    }
                }
                progress(ReadProgress {
                    items: listed.len() + warnings.len(),
                });
                match page.next_page_token.filter(|next| !next.is_empty()) {
                    None => return Ok::<_, DriveError>(()),
                    Some(next) if !seen.insert(next.clone()) => {
                        return Err(DriveError::Decode(
                            "Google Drive paging token repeated".into(),
                        ));
                    }
                    Some(next) => token = Some(next),
                }
            }
        }
        .instrument(tracing::info_span!("import.drive.read.files"))
        .await?;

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
        file: &FileId,
        format: ExportFormat,
    ) -> Result<Vec<u8>, DriveError> {
        let session = self.session(user).await?;
        let bytes = fetch(
            &session,
            &DriveRead::Export {
                file: file.clone(),
                format,
            },
        )
        .await?;
        tracing::Span::current().record("bytes", bytes.len());
        Ok(bytes)
    }

    #[tracing::instrument(name = "import.drive.download", skip_all, fields(bytes), err)]
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &FileId,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError> {
        let session = self.session(user).await?;
        let bytes = fetch(&session, &DriveRead::Download { file: file.clone() }).await?;
        let size = bytes.len() as u64;
        tracing::Span::current().record("bytes", size);
        if size > limit {
            return Err(DriveError::TooLarge { bytes: size, limit });
        }
        Ok(bytes)
    }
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
    serde_json::from_value(value).map_err(|error| DriveError::Decode(error.to_string()))
}

async fn fetch<S: ApiConnectionsService>(
    session: &Session<S>,
    read: &DriveRead,
) -> Result<Vec<u8>, DriveError> {
    session
        .read_bytes(&read.url(None)?, read.accept())
        .await
        .map(|download| download.bytes)
        .map_err(map_error)
}

fn item(file: WireFile) -> Result<Item, DriveError> {
    let size = file
        .size
        .map(|size| {
            size.parse::<u64>()
                .map_err(|_| DriveError::Decode("a Drive file size is not a number".into()))
        })
        .transpose()?;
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
