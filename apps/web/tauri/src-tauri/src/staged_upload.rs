//! Uploads files that native code holds on disk straight to a presigned URL,
//! so their bytes never pass through JS or IPC. iOS and Android stage shared,
//! pasted and photo-library files in the app cache; desktop registers the
//! files the user picks, drops or pastes (`desktop::upload_files`).

use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use staged_upload_constants::{
    PASTEBOARD_STAGING_DIRECTORY_NAME, PASTEBOARD_TOKEN_PREFIX,
    PHOTO_LIBRARY_STAGING_DIRECTORY_NAME, PHOTO_LIBRARY_TOKEN_PREFIX,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tauri::ipc::{Channel, JavaScriptChannelId};
use tauri::{AppHandle, Manager, Runtime, Webview};
use tokio::io::{AsyncRead, ReadBuf};
use tokio_util::sync::CancellationToken;
use url::Url;
#[cfg(any(target_os = "ios", desktop))]
use uuid::Uuid;

const STAGED_FILE_TTL_SECS: u64 = 60 * 60 * 24;

/// An upload fails once no body bytes have been read for this long. The body
/// is read ahead of the socket by at most its send buffer, so a slow link
/// still reads every few seconds; a dead one stops. A total timeout would
/// instead fail every large file on a slow link.
/// How long storage may take to answer once the whole file has been read.
const UPLOAD_RESPONSE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const UPLOAD_IDLE_TIMEOUT: Duration = Duration::from_secs(120);

/// How often an upload reports its progress and checks for a stall.
const UPLOAD_TICK: Duration = Duration::from_millis(250);

const UPLOAD_CHUNK_BYTES: usize = 256 * 1024;

/// What a cancelled upload rejects with; JS matches it.
pub(crate) const UPLOAD_CANCELLED: &str = "upload cancelled";

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum StagedUploadSource {
    Share,
    Pasteboard,
    PhotoLibrary,
    /// A file the user picked or dropped in the desktop app, read from where
    /// it is: nothing is copied, and nothing is deleted after the upload.
    DesktopFile,
}

impl StagedUploadSource {
    /// Sources staged in a directory of the app cache.
    const STAGED: [Self; 3] = [Self::Share, Self::Pasteboard, Self::PhotoLibrary];

    fn directory_name(self) -> Option<&'static str> {
        match self {
            Self::Share => Some("ios-share-staging"),
            Self::Pasteboard => Some(PASTEBOARD_STAGING_DIRECTORY_NAME),
            Self::PhotoLibrary => Some(PHOTO_LIBRARY_STAGING_DIRECTORY_NAME),
            Self::DesktopFile => None,
        }
    }

    fn token_prefix(self) -> &'static str {
        match self {
            Self::Share => "share-stage-",
            Self::Pasteboard => PASTEBOARD_TOKEN_PREFIX,
            Self::PhotoLibrary => PHOTO_LIBRARY_TOKEN_PREFIX,
            Self::DesktopFile => "desktop-file-",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Share => "staged shared file",
            Self::Pasteboard => "staged pasteboard image",
            Self::PhotoLibrary => "staged photo library media",
            Self::DesktopFile => "desktop file",
        }
    }

    fn not_found_error(self) -> &'static str {
        match self {
            Self::Share => "staged shared file not found",
            Self::Pasteboard => "staged pasteboard image not found",
            Self::PhotoLibrary => "staged photo library media not found",
            Self::DesktopFile => "desktop file not found",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Share => "share",
            Self::Pasteboard => "pasteboard",
            Self::PhotoLibrary => "photo-library",
            Self::DesktopFile => "desktop-file",
        }
    }
}

#[cfg(any(target_os = "ios", desktop))]
pub(crate) fn next_stage_token(source: StagedUploadSource) -> String {
    format!("{}{}", source.token_prefix(), Uuid::new_v4().simple())
}

pub(crate) fn is_valid_stage_token(source: StagedUploadSource, token: &str) -> bool {
    token.starts_with(source.token_prefix())
        && token.len() <= 128
        && token.bytes().all(|byte| {
            matches!(
                byte,
                b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'-' | b'_'
            )
        })
}

pub(crate) fn staging_dir_path<R: Runtime>(
    app: &AppHandle<R>,
    source: StagedUploadSource,
) -> Result<PathBuf, String> {
    let directory_name = source
        .directory_name()
        .ok_or_else(|| format!("{} has no staging directory", source.description()))?;
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|error| format!("failed to resolve app cache directory: {error}"))?
        .join(directory_name))
}

pub(crate) fn cleanup_stale_staged_files<R: Runtime>(app: &AppHandle<R>) {
    for source in StagedUploadSource::STAGED {
        cleanup_stale_staged_files_for(app, source);
    }
}

fn cleanup_stale_staged_files_for<R: Runtime>(app: &AppHandle<R>, source: StagedUploadSource) {
    let Ok(staging_dir) = staging_dir_path(app, source) else {
        return;
    };

    let Ok(entries) = std::fs::read_dir(&staging_dir) else {
        return;
    };

    let cutoff = std::time::SystemTime::now()
        .checked_sub(std::time::Duration::from_secs(STAGED_FILE_TTL_SECS))
        .unwrap_or(std::time::UNIX_EPOCH);

    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };

        if !metadata.is_file() {
            continue;
        }

        let modified = metadata.modified().or_else(|_| metadata.created());
        let should_remove = modified.map(|time| time < cutoff).unwrap_or(false);

        if should_remove {
            let _ = std::fs::remove_file(entry.path());
        }
    }

    let _ = std::fs::remove_dir(staging_dir);
}

fn ensure_staging_dir<R: Runtime>(
    app: &AppHandle<R>,
    source: StagedUploadSource,
) -> Result<PathBuf, String> {
    let dir = staging_dir_path(app, source)?;
    std::fs::create_dir_all(&dir).map_err(|error| {
        format!(
            "failed to create {} directory: {error}",
            source.description()
        )
    })?;
    Ok(dir)
}

#[cfg(target_os = "ios")]
pub(crate) fn staged_file_path_for_name<R: Runtime>(
    app: &AppHandle<R>,
    source: StagedUploadSource,
    token: &str,
    source_name: &str,
) -> Result<PathBuf, String> {
    if !is_valid_stage_token(source, token) {
        return Err(format!("invalid {} token", source.description()));
    }

    let file_name = std::path::Path::new(source_name)
        .file_name()
        .and_then(|file_name| file_name.to_str())
        .filter(|file_name| *file_name == source_name)
        .ok_or_else(|| format!("invalid {} source name", source.description()))?;

    Ok(ensure_staging_dir(app, source)?.join(format!("{token}-{file_name}")))
}

pub(crate) fn staged_file_path<R: Runtime>(
    app: &AppHandle<R>,
    source: StagedUploadSource,
    token: &str,
) -> Result<PathBuf, String> {
    if !is_valid_stage_token(source, token) {
        return Err(format!("invalid {} token", source.description()));
    }

    let staging_dir = ensure_staging_dir(app, source)?;
    let legacy_path = staging_dir.join(token);
    if legacy_path.is_file() {
        return Ok(legacy_path);
    }

    let prefix = format!("{token}-");
    let entries = std::fs::read_dir(&staging_dir)
        .map_err(|error| format!("failed to read {} directory: {error}", source.description()))?;

    for entry in entries {
        let entry = entry
            .map_err(|error| format!("failed to inspect {}: {error}", source.description()))?;
        let file_name = entry.file_name();
        if file_name.to_string_lossy().starts_with(&prefix) {
            let path = entry.path();
            if path.is_file() {
                return Ok(path);
            }
        }
    }

    Err(source.not_found_error().to_string())
}

/// Cancellation handles of the uploads JS can still cancel, by upload id.
#[derive(Default)]
pub(crate) struct ActiveUploads(Mutex<HashMap<String, CancellationToken>>);

impl ActiveUploads {
    /// The handle for `upload_id`. A cancel that arrived before its upload
    /// started left a cancelled handle, so the upload stops at once.
    fn begin(&self, upload_id: &str) -> CancellationToken {
        self.0
            .lock()
            .unwrap()
            .entry(upload_id.to_string())
            .or_default()
            .clone()
    }

    fn finish(&self, upload_id: &str) {
        self.0.lock().unwrap().remove(upload_id);
    }

    fn cancel(&self, upload_id: &str) {
        self.0
            .lock()
            .unwrap()
            .entry(upload_id.to_string())
            .or_default()
            .cancel();
    }
}

/// Bytes of an upload's body read so far, sent to JS as the upload runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UploadProgress {
    pub(crate) sent: u64,
    pub(crate) total: u64,
}

/// Uploads a staged file. `upload_id` lets `cancel_staged_upload` stop it and
/// `on_progress` receives [`UploadProgress`]; both are optional, so frontends
/// that predate them keep working.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn upload_staged_file_to_presigned_url<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    source: StagedUploadSource,
    token: String,
    upload_url: String,
    mime_type: String,
    checksum_sha256: Option<String>,
    upload_id: Option<String>,
    on_progress: Option<JavaScriptChannelId>,
) -> Result<(), String> {
    let span = tracing::info_span!(
        "file_upload.native_put",
        source = source.label(),
        bytes = tracing::field::Empty,
        outcome = tracing::field::Empty,
    );

    let description = source.description();
    let progress = on_progress.map(|id| id.channel_on::<R, UploadProgress>(webview));
    let active = app.state::<ActiveUploads>();
    // Taken before anything can fail, so `finish` always releases it.
    let cancel = upload_id
        .as_deref()
        .map(|upload_id| active.begin(upload_id))
        .unwrap_or_default();

    let upload = async {
        let path = staged_upload_path(&app, source, &token)?;
        let bytes = upload_file_to_presigned_url(
            &path,
            &upload_url,
            &mime_type,
            description,
            checksum_sha256.as_deref(),
            UploadControl {
                progress: progress.as_ref(),
                cancel: &cancel,
            },
        )
        .await?;
        Ok::<_, String>((path, bytes))
    };
    let result = tracing::Instrument::instrument(upload, span.clone()).await;
    if let Some(upload_id) = upload_id.as_deref() {
        active.finish(upload_id);
    }
    match &result {
        Ok((_, bytes)) => {
            span.record("bytes", bytes);
            span.record("outcome", "uploaded");
        }
        Err(error) if error == UPLOAD_CANCELLED => {
            span.record("outcome", "cancelled");
        }
        Err(_) => {
            // The error can quote the storage service's response; JS reports it.
            span.record("outcome", "failed");
            tracing::warn!(parent: &span, "staged upload failed");
        }
    }
    let (path, _) = result?;

    // The user's own file, not a staged copy.
    if matches!(source, StagedUploadSource::DesktopFile) {
        return Ok(());
    }

    // Android keeps a durable incoming-share queue until the composer sends or
    // cancels. An eager attachment upload must not invalidate that queue during
    // an auth detour, a second incoming share, or a process restart.
    #[cfg(target_os = "android")]
    if matches!(source, StagedUploadSource::Share) {
        return Ok(());
    }

    if let Err(error) = tokio::fs::remove_file(&path).await
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(
            "failed to delete {} after upload {}: {}",
            description,
            path.display(),
            error
        );
    }

    Ok(())
}

/// Stops the upload started with `upload_id`; it rejects with
/// [`UPLOAD_CANCELLED`]. Cancelling an upload that already ended does nothing.
#[tauri::command]
pub(crate) fn cancel_staged_upload<R: Runtime>(app: AppHandle<R>, upload_id: String) {
    app.state::<ActiveUploads>().cancel(&upload_id);
}

fn staged_upload_path<R: Runtime>(
    app: &AppHandle<R>,
    source: StagedUploadSource,
    token: &str,
) -> Result<PathBuf, String> {
    match source {
        #[cfg(desktop)]
        StagedUploadSource::DesktopFile => {
            crate::desktop::upload_files::registered_path(app, token)
        }
        #[cfg(not(desktop))]
        StagedUploadSource::DesktopFile => Err(source.not_found_error().to_string()),
        _ => staged_file_path(app, source, token),
    }
}

/// What the caller of [`upload_file_to_presigned_url`] can see and stop.
#[derive(Clone, Copy)]
pub(crate) struct UploadControl<'a> {
    pub(crate) progress: Option<&'a Channel<UploadProgress>>,
    pub(crate) cancel: &'a CancellationToken,
}

/// Counts the bytes read from the upload body and when they were read.
struct Transfer {
    sent: AtomicU64,
    last_read: Mutex<Instant>,
}

impl Transfer {
    fn new() -> Self {
        Self {
            sent: AtomicU64::new(0),
            last_read: Mutex::new(Instant::now()),
        }
    }

    fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    fn idle_for(&self) -> Duration {
        self.last_read.lock().unwrap().elapsed()
    }
}

struct CountingReader<R> {
    inner: R,
    transfer: Arc<Transfer>,
}

impl<R: AsyncRead + Unpin> AsyncRead for CountingReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let poll = Pin::new(&mut self.inner).poll_read(cx, buf);
        let read = buf.filled().len() - before;
        if read > 0 {
            self.transfer.sent.fetch_add(read as u64, Ordering::Relaxed);
            *self.transfer.last_read.lock().unwrap() = Instant::now();
        }
        poll
    }
}

/// Streams `path` to a presigned PUT URL and returns the bytes sent. The file
/// is read in chunks as the socket takes them, never whole.
pub(crate) async fn upload_file_to_presigned_url(
    path: &Path,
    upload_url: &str,
    mime_type: &str,
    description: &str,
    checksum_sha256: Option<&str>,
    control: UploadControl<'_>,
) -> Result<u64, String> {
    upload_file_with_idle_timeout(
        path,
        upload_url,
        mime_type,
        description,
        checksum_sha256,
        control,
        UPLOAD_IDLE_TIMEOUT,
    )
    .await
}

async fn upload_file_with_idle_timeout(
    path: &Path,
    upload_url: &str,
    mime_type: &str,
    description: &str,
    checksum_sha256: Option<&str>,
    control: UploadControl<'_>,
    idle_timeout: Duration,
) -> Result<u64, String> {
    let upload_url = Url::parse(upload_url)
        .map_err(|error| format!("invalid {description} upload URL: {error}"))?;
    if !matches!(upload_url.scheme(), "http" | "https") {
        return Err(format!("invalid {description} upload URL scheme"));
    }

    let file = tokio::fs::File::open(path)
        .await
        .map_err(|error| format!("failed to open {description}: {error}"))?;
    let size = file
        .metadata()
        .await
        .map_err(|error| format!("failed to read {description} metadata: {error}"))?
        .len();

    let transfer = Arc::new(Transfer::new());
    let reader = CountingReader {
        inner: file,
        transfer: transfer.clone(),
    };
    let body = reqwest::Body::wrap_stream(tokio_util::io::ReaderStream::with_capacity(
        reader,
        UPLOAD_CHUNK_BYTES,
    ));
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("failed to build HTTP client: {error}"))?;

    let mut request = client.put(upload_url).body(body);
    if !mime_type.is_empty() {
        request = request.header(CONTENT_TYPE, mime_type);
    }
    if let Some(checksum) = checksum_sha256 {
        request = request.header("x-amz-checksum-sha256", checksum);
    }

    let report = |sent: u64| {
        if let Some(progress) = control.progress {
            let _ = progress.send(UploadProgress { sent, total: size });
        }
    };

    let send = request.header(CONTENT_LENGTH, size.to_string()).send();
    tokio::pin!(send);
    let mut ticker = tokio::time::interval(UPLOAD_TICK);
    let mut reported = None;
    let response = loop {
        tokio::select! {
            response = &mut send => {
                // Without the URL: it carries the presigned signature.
                break response.map_err(|error| {
                    format!("failed to upload {description}: {}", error.without_url())
                })?;
            }
            () = control.cancel.cancelled() => return Err(UPLOAD_CANCELLED.to_string()),
            _ = ticker.tick() => {
                let sent = transfer.sent();
                if reported != Some(sent) {
                    reported = Some(sent);
                    report(sent);
                }
                // Once the whole file is read, the socket's buffer drains
                // and storage answers with no further reads to show for it.
                let limit = if sent < size { idle_timeout } else { UPLOAD_RESPONSE_TIMEOUT };
                if transfer.idle_for() > limit {
                    return Err(format!(
                        "failed to upload {description}: no progress for {} seconds",
                        limit.as_secs()
                    ));
                }
            }
        }
    };

    let status = response.status();
    if status.is_success() {
        report(size);
        return Ok(size);
    }

    // Bounded and cancellable: storage can send a status and stall the body.
    let detail = tokio::select! {
        text = tokio::time::timeout(UPLOAD_RESPONSE_TIMEOUT, response.text()) => {
            text.ok().and_then(Result::ok).unwrap_or_default()
        }
        () = control.cancel.cancelled() => return Err(UPLOAD_CANCELLED.to_string()),
    };
    if detail.trim().is_empty() {
        return Err(format!("failed to upload {description}: HTTP {status}"));
    }
    Err(format!(
        "failed to upload {description}: HTTP {status}: {}",
        detail.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tauri::ipc::InvokeResponseBody;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// What the test server received.
    struct Received {
        head: String,
        body_len: usize,
    }

    /// Serves one request: reads it whole unless `read_body` is false, then
    /// answers with `status`.
    async fn serve_once(
        status: &'static str,
        read_body: bool,
    ) -> (String, tokio::task::JoinHandle<Option<Received>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/upload", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = Vec::new();
            let mut chunk = vec![0; 64 * 1024];
            let head_end = loop {
                let read = socket.read(&mut chunk).await.ok()?;
                if read == 0 {
                    return None;
                }
                buffer.extend_from_slice(&chunk[..read]);
                if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                    break end + 4;
                }
            };
            let head = String::from_utf8_lossy(&buffer[..head_end]).to_lowercase();
            if !read_body {
                // Hold the connection open without reading.
                tokio::time::sleep(Duration::from_secs(30)).await;
                return None;
            }
            let length: usize = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            let mut body_len = buffer.len() - head_end;
            while body_len < length {
                let read = socket.read(&mut chunk).await.ok()?;
                if read == 0 {
                    break;
                }
                body_len += read;
            }
            let response =
                format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            socket.write_all(response.as_bytes()).await.ok()?;
            Some(Received { head, body_len })
        });
        (url, server)
    }

    fn file_of(len: usize) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let block = vec![7u8; 1024 * 1024];
        let mut left = len;
        while left > 0 {
            let take = left.min(block.len());
            file.write_all(&block[..take]).unwrap();
            left -= take;
        }
        file.flush().unwrap();
        file
    }

    /// `(sent, total)` pairs a progress channel received.
    type SeenProgress = Arc<Mutex<Vec<(u64, u64)>>>;

    fn progress_channel() -> (Channel<UploadProgress>, SeenProgress) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(json) = body {
                let value: serde_json::Value = serde_json::from_str(&json).unwrap();
                sink.lock().unwrap().push((
                    value["sent"].as_u64().unwrap(),
                    value["total"].as_u64().unwrap(),
                ));
            }
            Ok(())
        });
        (channel, seen)
    }

    #[tokio::test]
    async fn streams_the_file_with_its_headers_and_reports_progress() {
        let file = file_of(3 * 1024 * 1024 + 17);
        let (url, server) = serve_once("200 OK", true).await;
        let (channel, seen) = progress_channel();
        let cancel = CancellationToken::new();

        let sent = upload_file_to_presigned_url(
            file.path(),
            &url,
            "video/mp4",
            "desktop file",
            Some("c2hh"),
            UploadControl {
                progress: Some(&channel),
                cancel: &cancel,
            },
        )
        .await
        .unwrap();

        let total = 3 * 1024 * 1024 + 17;
        assert_eq!(sent, total);
        let received = server.await.unwrap().unwrap();
        assert_eq!(received.body_len as u64, total);
        assert!(received.head.starts_with("put /upload"));
        assert!(received.head.contains("content-type: video/mp4"));
        assert!(received.head.contains("x-amz-checksum-sha256: c2hh"));
        assert!(received.head.contains(&format!("content-length: {total}")));

        let seen = seen.lock().unwrap();
        assert_eq!(seen.last(), Some(&(total, total)));
        assert!(seen.iter().all(|(_, of)| *of == total));
        assert!(seen.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    }

    #[tokio::test]
    async fn reports_a_rejected_upload() {
        let file = file_of(10);
        let (url, _server) = serve_once("403 Forbidden", true).await;
        let cancel = CancellationToken::new();
        let error = upload_file_to_presigned_url(
            file.path(),
            &url,
            "",
            "desktop file",
            None,
            UploadControl {
                progress: None,
                cancel: &cancel,
            },
        )
        .await
        .unwrap_err();
        assert!(error.contains("HTTP 403"), "{error}");
    }

    #[tokio::test]
    async fn stops_when_cancelled() {
        let file = file_of(64 * 1024 * 1024);
        let (url, _server) = serve_once("200 OK", false).await;
        let cancel = CancellationToken::new();
        let canceller = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            canceller.cancel();
        });
        let error = upload_file_to_presigned_url(
            file.path(),
            &url,
            "",
            "desktop file",
            None,
            UploadControl {
                progress: None,
                cancel: &cancel,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error, UPLOAD_CANCELLED);
    }

    #[tokio::test]
    async fn fails_a_stalled_upload_without_a_total_timeout() {
        let file = file_of(64 * 1024 * 1024);
        let (url, _server) = serve_once("200 OK", false).await;
        let cancel = CancellationToken::new();
        let error = upload_file_with_idle_timeout(
            file.path(),
            &url,
            "",
            "desktop file",
            None,
            UploadControl {
                progress: None,
                cancel: &cancel,
            },
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert!(error.contains("no progress"), "{error}");
    }

    /// Measures memory for the PR: run it alone with `/usr/bin/time -l` and
    /// compare the peak with a trivial test's. Ignored because it writes and
    /// sends 200 MB.
    #[tokio::test]
    #[ignore]
    async fn streams_a_200_mb_file_in_bounded_memory() {
        let total = 200 * 1024 * 1024;
        let file = file_of(total);
        let (url, server) = serve_once("200 OK", true).await;
        let cancel = CancellationToken::new();
        let sent = upload_file_to_presigned_url(
            file.path(),
            &url,
            "video/mp4",
            "desktop file",
            None,
            UploadControl {
                progress: None,
                cancel: &cancel,
            },
        )
        .await
        .unwrap();
        assert_eq!(sent, total as u64);
        assert_eq!(server.await.unwrap().unwrap().body_len, total);
    }

    #[test]
    fn a_cancel_before_the_upload_starts_still_stops_it() {
        let active = ActiveUploads::default();
        active.cancel("upload-1");
        assert!(active.begin("upload-1").is_cancelled());
        active.finish("upload-1");
        assert!(!active.begin("upload-1").is_cancelled());
    }

    #[test]
    fn desktop_file_tokens_have_their_own_prefix() {
        assert!(is_valid_stage_token(
            StagedUploadSource::DesktopFile,
            "desktop-file-0123abcd"
        ));
        assert!(!is_valid_stage_token(
            StagedUploadSource::DesktopFile,
            "paste-stage-0123abcd"
        ));
        assert!(!is_valid_stage_token(
            StagedUploadSource::DesktopFile,
            "desktop-file-../etc"
        ));
        assert!(StagedUploadSource::DesktopFile.directory_name().is_none());
    }
}
