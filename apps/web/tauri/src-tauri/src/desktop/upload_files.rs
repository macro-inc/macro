//! Hands Rust the user's own files for uploads, so they stream from disk to
//! storage (`staged_upload::upload_staged_file_to_presigned_url`). Uploading
//! a `File` through the Tauri HTTP plugin instead copies every byte into the
//! renderer and across IPC, which crashes the app for large videos.
//!
//! Files arrive three ways, and none is copied:
//! - the native picker (`pick_desktop_upload_files`), on macOS and Windows;
//! - a drop onto the window: the webview runtime reports the dropped paths as
//!   `DragDrop` events ([`record_drag_drop`]), and JS then asks for the dropped
//!   `File` it holds by name, size and modification time
//!   (`stage_desktop_upload_file`);
//! - a paste, which `super::pasteboard` stages separately.
//!
//! A dropped file Rust can't place (no matching drop path: the drop bridge
//! missed it, or the runtime reported no path) is copied instead: JS sends its
//! bytes in bounded raw-binary chunks (`begin_desktop_upload_copy`,
//! `append_desktop_upload_copy`) into the app cache, never as the JSON number
//! array the HTTP plugin builds, and Rust uploads the copy from disk.
//!
//! Each file is registered under a `desktop-file-` token by its path. JS only
//! ever names a file the user handed over, so it can't make Rust read any
//! other path.

use crate::staged_upload::{StagedUploadSource, is_valid_stage_token, next_stage_token};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::fs::Metadata;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, DragDropEvent, Manager, Runtime};

/// How long a drop stays matchable. Uploads start when the drop lands, but a
/// composer may hold a dropped file until its message is sent.
const DROPPED_PATH_TTL: Duration = Duration::from_secs(60 * 60);
const MAX_DROPPED_PATHS: usize = 1024;

/// File systems keep modification times at different precisions, and the
/// browser rounds them to milliseconds.
const MODIFIED_TOLERANCE_MS: f64 = 2_000.0;

/// Where copies of files Rust couldn't place live, under the app cache.
const COPY_DIRECTORY_NAME: &str = "desktop-upload-copies";
/// Copies older than this are removed when the next copy starts. Every copy
/// from an earlier run is removed at launch: its token died with that run.
const COPY_TTL: Duration = Duration::from_secs(60 * 60 * 6);
/// The largest chunk JS may send at once, so one IPC body stays small.
const MAX_COPY_CHUNK_BYTES: usize = 16 * 1024 * 1024;
const COPY_TOKEN_HEADER: &str = "x-desktop-upload-token";
const COPY_OFFSET_HEADER: &str = "x-desktop-upload-offset";

#[derive(Default)]
pub(crate) struct DesktopUploadFiles {
    dropped: Mutex<VecDeque<DroppedPath>>,
    registered: Mutex<HashMap<String, RegisteredFile>>,
    copies: Mutex<HashMap<String, Arc<Mutex<FileCopy>>>>,
}

/// A copy JS is filling in, chunk by chunk, in order.
struct FileCopy {
    path: PathBuf,
    size: u64,
    written: u64,
}

struct DroppedPath {
    path: PathBuf,
    at: Instant,
}

struct RegisteredFile {
    path: PathBuf,
    sha256: Option<FileDigest>,
}

/// A file's SHA-256 and the size and modification time it had when hashed,
/// so an edit since then hashes it again.
#[derive(Clone)]
struct FileDigest {
    sha256: String,
    version: FileVersion,
}

#[derive(Clone, Copy, PartialEq)]
struct FileVersion {
    len: u64,
    modified: Option<f64>,
}

impl FileVersion {
    fn of(metadata: &Metadata) -> Self {
        Self {
            len: metadata.len(),
            modified: modified_millis(metadata),
        }
    }
}

/// A registered file, as JS sees it (`NativeStagedUploadData`).
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopUploadFile {
    token: String,
    name: String,
    mime_type: String,
    size: u64,
    last_modified: Option<f64>,
    /// Set for picked files, which JS only has as placeholders; it previews
    /// them through the asset protocol.
    preview_path: Option<String>,
}

/// What this build can do, so JS can choose a picker inside the click that
/// opens it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopUploadSupport {
    picker: bool,
}

impl DesktopUploadFiles {
    fn record_dropped(&self, paths: &[PathBuf]) {
        // A runtime that only knows a dropped file's name reports it as a
        // relative path, which would resolve against the working directory.
        let paths: Vec<&PathBuf> = paths.iter().filter(|path| path.is_absolute()).collect();
        let now = Instant::now();
        let mut dropped = self.dropped.lock().unwrap();
        dropped.retain(|entry| {
            now.duration_since(entry.at) < DROPPED_PATH_TTL && !paths.contains(&&entry.path)
        });
        dropped.extend(paths.iter().map(|path| DroppedPath {
            path: (*path).clone(),
            at: now,
        }));
        while dropped.len() > MAX_DROPPED_PATHS {
            dropped.pop_front();
        }
    }

    /// The dropped file with this name, size and modification time
    /// (milliseconds since the epoch, as `File.lastModified` has it). None
    /// when several dropped files match: either could be the one JS holds.
    fn find_dropped(
        &self,
        name: &str,
        size: u64,
        last_modified: f64,
    ) -> Option<(PathBuf, Metadata)> {
        let candidates: Vec<PathBuf> = {
            let now = Instant::now();
            let dropped = self.dropped.lock().unwrap();
            dropped
                .iter()
                .rev()
                .filter(|entry| now.duration_since(entry.at) < DROPPED_PATH_TTL)
                .filter(|entry| entry.path.file_name().and_then(|n| n.to_str()) == Some(name))
                .map(|entry| entry.path.clone())
                .collect()
        };
        let mut matches = candidates.into_iter().filter_map(|path| {
            let metadata = std::fs::metadata(&path).ok()?;
            let modified = modified_millis(&metadata);
            let matches = metadata.is_file()
                && metadata.len() == size
                && modified.is_some_and(|modified| {
                    (modified - last_modified).abs() <= MODIFIED_TOLERANCE_MS
                });
            matches.then_some((path, metadata))
        });
        let found = matches.next()?;
        matches.next().is_none().then_some(found)
    }

    fn register(&self, path: PathBuf) -> String {
        let token = next_stage_token(StagedUploadSource::DesktopFile);
        self.registered
            .lock()
            .unwrap()
            .insert(token.clone(), RegisteredFile { path, sha256: None });
        token
    }

    /// Starts an empty copy of a file named `name` with `size` bytes in
    /// `dir/<uuid>/`, registered under a new token. A zero-byte copy is
    /// complete at once.
    fn begin_copy(&self, dir: &Path, name: &str, size: u64) -> Result<DesktopUploadFile, String> {
        if name.is_empty() || Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) {
            return Err("invalid file name".to_string());
        }
        let copy_dir = dir.join(uuid::Uuid::new_v4().simple().to_string());
        std::fs::create_dir_all(&copy_dir)
            .map_err(|error| format!("failed to create the copy directory: {error}"))?;
        let path = copy_dir.join(name);
        std::fs::File::create(&path)
            .map_err(|error| format!("failed to create the copy: {error}"))?;
        let token = self.register(path.clone());
        // An empty file is complete as created: no chunk will ever arrive
        // for it, so it never enters `copies`.
        if size > 0 {
            self.copies.lock().unwrap().insert(
                token.clone(),
                Arc::new(Mutex::new(FileCopy {
                    path: path.clone(),
                    size,
                    written: 0,
                })),
            );
        }
        Ok(DesktopUploadFile {
            mime_type: mime_type(&path),
            token,
            name: name.to_string(),
            size,
            last_modified: None,
            preview_path: None,
        })
    }

    /// Appends `bytes` at `offset`, which must be where the copy ends.
    /// Returns the bytes written so far. A failed write discards the copy,
    /// and a complete copy stops taking chunks.
    fn append_copy(&self, token: &str, offset: u64, bytes: &[u8]) -> Result<u64, String> {
        let copy = self
            .copies
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .ok_or_else(|| "desktop file copy not found".to_string())?;
        let mut copy = copy.lock().unwrap();
        if offset != copy.written {
            return Err(format!(
                "copy chunk out of order: expected offset {}, got {offset}",
                copy.written
            ));
        }
        let end = copy.written + bytes.len() as u64;
        if end > copy.size {
            return Err("copy chunk past the end of the file".to_string());
        }
        let written = std::fs::OpenOptions::new()
            .append(true)
            .open(&copy.path)
            .and_then(|mut file| file.write_all(bytes));
        if let Err(error) = written {
            self.discard_copy(token, &copy.path);
            return Err(format!("failed to write the copy: {error}"));
        }
        copy.written = end;
        if end == copy.size {
            self.copies.lock().unwrap().remove(token);
        }
        Ok(end)
    }

    /// Forgets a copy and removes its directory.
    fn discard_copy(&self, token: &str, path: &Path) {
        self.copies.lock().unwrap().remove(token);
        self.registered.lock().unwrap().remove(token);
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Whether `token` names a copy that has not received all its bytes
    /// (complete copies leave `copies`).
    fn copy_incomplete(&self, token: &str) -> bool {
        self.copies.lock().unwrap().contains_key(token)
    }

    fn path(&self, token: &str) -> Option<PathBuf> {
        self.registered
            .lock()
            .unwrap()
            .get(token)
            .map(|file| file.path.clone())
    }

    /// The cached SHA-256, if the file still has the size and modification
    /// time it was hashed at.
    fn sha256(&self, token: &str, version: FileVersion) -> Option<String> {
        self.registered
            .lock()
            .unwrap()
            .get(token)
            .and_then(|file| file.sha256.as_ref())
            .filter(|digest| digest.version == version)
            .map(|digest| digest.sha256.clone())
    }

    fn set_sha256(&self, token: &str, sha256: &str, version: FileVersion) {
        if let Some(file) = self.registered.lock().unwrap().get_mut(token) {
            file.sha256 = Some(FileDigest {
                sha256: sha256.to_string(),
                version,
            });
        }
    }

    fn describe(
        &self,
        path: PathBuf,
        metadata: &Metadata,
        preview: bool,
    ) -> Option<DesktopUploadFile> {
        let name = path.file_name()?.to_str()?.to_string();
        let preview_path = preview.then(|| path.to_string_lossy().into_owned());
        Some(DesktopUploadFile {
            mime_type: mime_type(&path),
            token: self.register(path),
            name,
            size: metadata.len(),
            last_modified: modified_millis(metadata),
            preview_path,
        })
    }
}

fn mime_type(path: &Path) -> String {
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string()
}

fn copy_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|error| format!("failed to resolve app cache directory: {error}"))?
        .join(COPY_DIRECTORY_NAME))
}

/// Removes every copy left by an earlier run, off the main thread. Called at
/// launch, before any copy of this run starts.
pub(crate) fn remove_copies_from_earlier_runs<R: Runtime>(app: &AppHandle<R>) {
    let Ok(dir) = copy_dir(app) else {
        return;
    };
    std::thread::spawn(move || {
        let _ = std::fs::remove_dir_all(dir);
    });
}

/// Removes copies (each in its own directory) older than [`COPY_TTL`].
fn remove_stale_copies(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let cutoff = SystemTime::now()
        .checked_sub(COPY_TTL)
        .unwrap_or(UNIX_EPOCH);
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .is_ok_and(|modified| modified < cutoff);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn modified_millis(metadata: &Metadata) -> Option<f64> {
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(modified.as_secs_f64() * 1000.0)
}

/// Records the paths of files dragged onto or dropped in a window. A drag
/// that never drops leaves paths JS never asks for.
pub(crate) fn record_drag_drop<R: Runtime>(app: &AppHandle<R>, event: &DragDropEvent) {
    let paths = match event {
        DragDropEvent::Enter { paths, .. } | DragDropEvent::Drop { paths, .. } => paths,
        _ => return,
    };
    if let Some(files) = app.try_state::<DesktopUploadFiles>() {
        files.record_dropped(paths);
    }
}

/// The path registered under a `desktop-file-` token.
pub(crate) fn registered_path<R: Runtime>(
    app: &AppHandle<R>,
    token: &str,
) -> Result<PathBuf, String> {
    if !is_valid_stage_token(StagedUploadSource::DesktopFile, token) {
        return Err("invalid desktop file token".to_string());
    }
    let files = app.state::<DesktopUploadFiles>();
    if files.copy_incomplete(token) {
        return Err("desktop file copy is incomplete".to_string());
    }
    files
        .path(token)
        .ok_or_else(|| "desktop file not found".to_string())
}

#[tauri::command]
pub(crate) fn desktop_upload_support() -> DesktopUploadSupport {
    DesktopUploadSupport {
        picker: cfg!(any(target_os = "macos", target_os = "windows")),
    }
}

/// Registers the dropped file JS holds as `name`, `size` and
/// `last_modified`, or returns `None` when no dropped path matches (a file
/// from a dropped folder, or a drop this runtime didn't report).
#[tauri::command]
#[tracing::instrument(
    name = "desktop.upload_files.stage_dropped",
    skip_all,
    fields(bytes = size, matched = tracing::field::Empty)
)]
pub(crate) async fn stage_desktop_upload_file<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    size: u64,
    last_modified: f64,
) -> Result<Option<DesktopUploadFile>, String> {
    let files = app.state::<DesktopUploadFiles>();
    let staged = files
        .find_dropped(&name, size, last_modified)
        .and_then(|(path, metadata)| files.describe(path, &metadata, false));
    tracing::Span::current().record("matched", staged.is_some());
    Ok(staged)
}

/// Starts a copy of a file JS holds but Rust couldn't place
/// (`stage_desktop_upload_file` returned `None`). JS then sends its bytes with
/// `append_desktop_upload_copy` and uploads the returned token once all have
/// arrived.
#[tauri::command]
#[tracing::instrument(name = "desktop.upload_files.begin_copy", skip_all, fields(bytes = size), err)]
pub(crate) async fn begin_desktop_upload_copy<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    size: u64,
) -> Result<DesktopUploadFile, String> {
    let dir = copy_dir(&app)?;
    let files = app.state::<DesktopUploadFiles>();
    tauri::async_runtime::spawn_blocking({
        let dir = dir.clone();
        move || remove_stale_copies(&dir)
    })
    .await
    .map_err(|error| format!("copy cleanup task failed: {error}"))?;
    files.begin_copy(&dir, &name, size)
}

/// Appends one chunk to a copy: the raw request body, at the offset in the
/// `x-desktop-upload-offset` header, for the token in
/// `x-desktop-upload-token`. Returns the bytes written so far.
#[tauri::command]
#[tracing::instrument(
    name = "desktop.upload_files.append_copy",
    skip_all,
    fields(bytes = tracing::field::Empty),
    err
)]
pub(crate) async fn append_desktop_upload_copy<R: Runtime>(
    app: AppHandle<R>,
    request: Request<'_>,
) -> Result<u64, String> {
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| format!("missing {name} header"))
    };
    let token = header(COPY_TOKEN_HEADER)?;
    if !is_valid_stage_token(StagedUploadSource::DesktopFile, &token) {
        return Err("invalid desktop file token".to_string());
    }
    let offset: u64 = header(COPY_OFFSET_HEADER)?
        .parse()
        .map_err(|_| "invalid copy offset".to_string())?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("copy chunk must be a raw body".to_string());
    };
    if bytes.len() > MAX_COPY_CHUNK_BYTES {
        return Err("copy chunk too large".to_string());
    }
    tracing::Span::current().record("bytes", bytes.len());
    let bytes = bytes.clone();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<DesktopUploadFiles>()
            .append_copy(&token, offset, &bytes)
    })
    .await
    .map_err(|error| format!("copy task failed: {error}"))?
}

/// The SHA-256 of a registered file, as lowercase hex. Drive needs it before
/// the upload; computed again only when the file's size or modification time
/// changed since the last time.
#[tauri::command]
#[tracing::instrument(
    name = "desktop.upload_files.hash",
    skip_all,
    fields(bytes = tracing::field::Empty),
    err
)]
pub(crate) async fn hash_desktop_upload_file<R: Runtime>(
    app: AppHandle<R>,
    token: String,
) -> Result<String, String> {
    let path = registered_path(&app, &token)?;
    let files = app.state::<DesktopUploadFiles>();
    let version = file_version(&path)?;
    if let Some(sha256) = files.sha256(&token, version) {
        return Ok(sha256);
    }
    let (sha256, version) = tauri::async_runtime::spawn_blocking(move || {
        let (sha256, _) = sha256_file(&path)?;
        // Read after hashing: a change during the read leaves a version the
        // next call won't match, so it hashes again.
        Ok::<_, String>((sha256, file_version(&path)?))
    })
    .await
    .map_err(|error| format!("hashing task failed: {error}"))??;
    tracing::Span::current().record("bytes", version.len);
    files.set_sha256(&token, &sha256, version);
    Ok(sha256)
}

fn file_version(path: &Path) -> Result<FileVersion, String> {
    std::fs::metadata(path)
        .map(|metadata| FileVersion::of(&metadata))
        .map_err(|error| format!("failed to read the file's metadata: {error}"))
}

/// Opens the system file picker and registers the chosen files. `accept`
/// holds the page's accept list (MIME types, `type/*`, `.ext`); an empty list,
/// or one with a type this can't map to extensions, shows every file.
#[cfg(any(target_os = "macos", target_os = "windows"))]
#[tauri::command]
#[tracing::instrument(
    name = "desktop.upload_files.pick",
    skip_all,
    fields(count = tracing::field::Empty),
    err
)]
pub(crate) async fn pick_desktop_upload_files<R: Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    multiple: bool,
    accept: Vec<String>,
) -> Result<Vec<DesktopUploadFile>, String> {
    let mut dialog = rfd::AsyncFileDialog::new().set_parent(&window);
    if let Some(extensions) = accepted_extensions(&accept) {
        dialog = dialog.add_filter("Supported files", &extensions);
    }
    let picked: Vec<PathBuf> = if multiple {
        dialog.pick_files().await.unwrap_or_default()
    } else {
        dialog.pick_file().await.into_iter().collect()
    }
    .into_iter()
    .map(|handle| handle.path().to_path_buf())
    .collect();

    let files = app.state::<DesktopUploadFiles>();
    let scope = app.asset_protocol_scope();
    let mut registered = Vec::with_capacity(picked.len());
    for path in picked {
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        // Lets the page preview the file through the asset protocol. Without
        // it the file still uploads; the page shows no preview.
        let preview = scope.allow_file(&path).is_ok();
        if let Some(file) = files.describe(path, &metadata, preview) {
            registered.push(file);
        }
    }
    tracing::Span::current().record("count", registered.len());
    Ok(registered)
}

/// The file extensions an accept list allows, or `None` to allow every file.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "windows", test)),
    allow(dead_code)
)]
fn accepted_extensions(accept: &[String]) -> Option<Vec<String>> {
    let mut extensions = Vec::new();
    for entry in accept {
        let entry = entry.trim().to_ascii_lowercase();
        if entry.is_empty() {
            continue;
        }
        if let Some(extension) = entry.strip_prefix('.') {
            extensions.push(extension.to_string());
            continue;
        }
        let known = match entry.split_once('/') {
            Some((top, "*")) => mime_guess::get_extensions(top, "*"),
            Some(_) => mime_guess::get_mime_extensions_str(&entry),
            None => None,
        }?;
        extensions.extend(known.iter().map(|extension| extension.to_string()));
    }
    extensions.sort();
    extensions.dedup();
    (!extensions.is_empty()).then_some(extensions)
}

/// The SHA-256 of a file as lowercase hex, and its length, read in 1 MiB
/// chunks.
pub(crate) fn sha256_file(path: &Path) -> Result<(String, u64), String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let mut file =
        std::fs::File::open(path).map_err(|error| format!("failed to open file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut bytes = 0u64;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("failed to hash file: {error}"))?;
        if read == 0 {
            break;
        }
        bytes += read as u64;
        hasher.update(&buffer[..read]);
    }
    let sha256 = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((sha256, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_file(dir: &Path, name: &str, contents: &[u8]) -> (PathBuf, f64) {
        let path = dir.join(name);
        std::fs::File::create(&path)
            .unwrap()
            .write_all(contents)
            .unwrap();
        let modified = modified_millis(&std::fs::metadata(&path).unwrap()).unwrap();
        (path, modified)
    }

    #[test]
    fn matches_a_dropped_file_by_name_size_and_modification_time() {
        let dir = tempfile::tempdir().unwrap();
        let (path, modified) = write_file(dir.path(), "clip.mp4", b"video");
        let files = DesktopUploadFiles::default();
        files.record_dropped(std::slice::from_ref(&path));

        let (found, _) = files.find_dropped("clip.mp4", 5, modified).unwrap();
        assert_eq!(found, path);
        assert!(
            files
                .find_dropped("clip.mp4", 5, modified + 1_000.0)
                .is_some()
        );

        assert!(files.find_dropped("clip.mp4", 6, modified).is_none());
        assert!(files.find_dropped("other.mp4", 5, modified).is_none());
        assert!(
            files
                .find_dropped("clip.mp4", 5, modified + 60_000.0)
                .is_none()
        );
    }

    #[test]
    fn matches_only_dropped_paths() {
        let dir = tempfile::tempdir().unwrap();
        let (_, modified) = write_file(dir.path(), "clip.mp4", b"video");
        let files = DesktopUploadFiles::default();
        files.record_dropped(&[dir.path().join("elsewhere.mp4")]);

        assert!(files.find_dropped("clip.mp4", 5, modified).is_none());
    }

    #[test]
    fn ignores_relative_drop_paths() {
        let files = DesktopUploadFiles::default();
        files.record_dropped(&[PathBuf::from("clip.mp4")]);
        assert!(files.dropped.lock().unwrap().is_empty());
    }

    #[test]
    fn keeps_a_bounded_number_of_drops() {
        let files = DesktopUploadFiles::default();
        let paths: Vec<PathBuf> = (0..MAX_DROPPED_PATHS + 10)
            .map(|index| PathBuf::from(format!("/dropped/{index}")))
            .collect();
        files.record_dropped(&paths);
        files.record_dropped(&paths[..1]);

        let dropped = files.dropped.lock().unwrap();
        assert_eq!(dropped.len(), MAX_DROPPED_PATHS);
        assert_eq!(dropped.back().unwrap().path, paths[0]);
    }

    #[test]
    fn registers_files_under_desktop_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let (path, modified) = write_file(dir.path(), "clip.mp4", b"video");
        let files = DesktopUploadFiles::default();
        let metadata = std::fs::metadata(&path).unwrap();

        let file = files.describe(path.clone(), &metadata, false).unwrap();
        assert!(is_valid_stage_token(
            StagedUploadSource::DesktopFile,
            &file.token
        ));
        assert_eq!(files.path(&file.token), Some(path.clone()));
        assert_eq!(file.name, "clip.mp4");
        assert_eq!(file.mime_type, "video/mp4");
        assert_eq!(file.size, 5);
        assert_eq!(file.last_modified, Some(modified));
        assert_eq!(file.preview_path, None);

        let picked = files.describe(path.clone(), &metadata, true).unwrap();
        assert_ne!(picked.token, file.token);
        assert_eq!(
            picked.preview_path,
            Some(path.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn leaves_ambiguous_drops_unmatched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("a")).unwrap();
        std::fs::create_dir(dir.path().join("b")).unwrap();
        let (first, modified) = write_file(&dir.path().join("a"), "report.pdf", b"one");
        let (second, _) = write_file(&dir.path().join("b"), "report.pdf", b"two");
        let files = DesktopUploadFiles::default();
        files.record_dropped(&[first, second]);

        assert!(files.find_dropped("report.pdf", 3, modified).is_none());
    }

    #[test]
    fn hashes_again_after_the_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let (path, _) = write_file(dir.path(), "clip.mp4", b"hello");
        let files = DesktopUploadFiles::default();
        let token = files.register(path.clone());
        let version = file_version(&path).unwrap();
        files.set_sha256(&token, "cached", version);
        assert_eq!(files.sha256(&token, version).as_deref(), Some("cached"));

        std::fs::write(&path, b"hello, world").unwrap();
        assert_eq!(files.sha256(&token, file_version(&path).unwrap()), None);
    }

    #[test]
    fn copies_a_file_in_order_and_registers_it_once_complete() {
        let dir = tempfile::tempdir().unwrap();
        let files = DesktopUploadFiles::default();
        let file = files.begin_copy(dir.path(), "clip.mov", 6).unwrap();
        assert_eq!(file.mime_type, "video/quicktime");
        assert_eq!(file.size, 6);
        assert!(files.copy_incomplete(&file.token));

        assert_eq!(files.append_copy(&file.token, 0, b"abc").unwrap(), 3);
        assert!(files.append_copy(&file.token, 0, b"abc").is_err());
        assert!(files.append_copy(&file.token, 3, b"defg").is_err());
        assert_eq!(files.append_copy(&file.token, 3, b"def").unwrap(), 6);
        assert!(!files.copy_incomplete(&file.token));
        assert!(files.append_copy(&file.token, 6, b"").is_err());

        let path = files.path(&file.token).unwrap();
        assert!(path.starts_with(dir.path()));
        assert_eq!(std::fs::read(path).unwrap(), b"abcdef");
    }

    #[test]
    fn completes_a_zero_byte_copy_without_any_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let files = DesktopUploadFiles::default();
        let file = files.begin_copy(dir.path(), "empty.txt", 0).unwrap();
        assert_eq!(file.size, 0);
        assert!(!files.copy_incomplete(&file.token));

        let path = files.path(&file.token).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
        assert_eq!(
            files.append_copy(&file.token, 0, b"").unwrap_err(),
            "desktop file copy not found"
        );
    }

    #[test]
    fn discards_a_copy_whose_write_fails() {
        let dir = tempfile::tempdir().unwrap();
        let files = DesktopUploadFiles::default();
        let file = files.begin_copy(dir.path(), "clip.mov", 6).unwrap();
        let path = files.path(&file.token).unwrap();
        // A directory in the copy's place makes the append fail.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();

        assert!(files.append_copy(&file.token, 0, b"abc").is_err());
        assert!(!path.parent().unwrap().exists());
        assert!(files.path(&file.token).is_none());
        assert!(!files.copy_incomplete(&file.token));
    }

    #[test]
    fn removes_stale_copies_only() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = dir.path().join("fresh");
        let stale = dir.path().join("stale");
        std::fs::create_dir(&fresh).unwrap();
        std::fs::create_dir(&stale).unwrap();
        let old = SystemTime::now() - COPY_TTL - Duration::from_secs(60);
        std::fs::File::open(&stale)
            .unwrap()
            .set_modified(old)
            .unwrap();

        remove_stale_copies(dir.path());
        assert!(fresh.exists());
        assert!(!stale.exists());
    }

    #[test]
    fn copies_only_plain_file_names() {
        let dir = tempfile::tempdir().unwrap();
        let files = DesktopUploadFiles::default();
        for name in ["", "..", "../clip.mov", "a/clip.mov"] {
            assert!(files.begin_copy(dir.path(), name, 1).is_err(), "{name}");
        }
        assert!(files.append_copy("desktop-file-missing", 0, b"a").is_err());
    }

    #[test]
    fn hashes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (path, _) = write_file(dir.path(), "hello.txt", b"hello");
        assert_eq!(
            sha256_file(&path).unwrap(),
            (
                "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_string(),
                5
            )
        );
    }

    #[test]
    fn maps_accept_lists_to_extensions() {
        let accept = |entries: &[&str]| {
            accepted_extensions(&entries.iter().map(|e| e.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(accept(&[]), None);
        assert_eq!(
            accept(&[".PDF", ".docx"]),
            Some(vec!["docx".to_string(), "pdf".to_string()])
        );
        let media = accept(&["image/*", "video/*", ".heic"]).unwrap();
        for extension in ["png", "jpg", "mp4", "mov", "heic"] {
            assert!(media.iter().any(|e| e == extension), "{extension}");
        }
        assert!(accept(&["video/mp4"]).unwrap().iter().any(|e| e == "mp4"));
        // A type with no known extensions can't be filtered without hiding
        // files the page would take.
        assert_eq!(accept(&["application/x-unknown-macro", ".pdf"]), None);
    }
}
