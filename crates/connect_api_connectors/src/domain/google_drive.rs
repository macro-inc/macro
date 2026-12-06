//! The `google_drive` connector's tools, over Google's Drive and Docs REST APIs.
//! The names Google's Drive MCP server also has match it, so callers don't
//! change; the search syntax is the API's own, and there are no content
//! snippets, because the API has neither. Editing, trash, and enumerating a
//! whole Drive are Connect's own. `files.delete` is no tool: the only permanent
//! delete here is `read_file_content`'s own temporary copy.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::domain::{
    models::{RestError, TRANSPORT},
    ports::DriveApi,
};

const FILE_FIELDS: &str = "id,name,mimeType,description,createdTime,modifiedTime,viewedByMeTime,sharedWithMeTime,starred,trashed,owners(emailAddress),parents,size,fileExtension,webViewLink,driveId,writersCanShare,capabilities(canEdit,canAddChildren,canMoveItemWithinDrive,canTrash,canUntrash),shortcutDetails(targetId,targetMimeType)";
const ALL_DRIVES: (&str, &str) = ("supportsAllDrives", "true");

const FOLDER: &str = "application/vnd.google-apps.folder";
const SHORTCUT: &str = "application/vnd.google-apps.shortcut";
const DOCUMENT: &str = "application/vnd.google-apps.document";
const SPREADSHEET: &str = "application/vnd.google-apps.spreadsheet";
const PRESENTATION: &str = "application/vnd.google-apps.presentation";

/// What `read_file_content` returns of one file. Models don't want more.
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const MAX_DOWNLOAD_BYTES: usize = 10 * 1024 * 1024;
/// Google's limit for one `uploadType=multipart` request.
const MAX_UPLOAD_BYTES: usize = 5 * 1024 * 1024;

const SEARCH_PAGE: (u32, u32) = (10, 100);
const LIST_PAGE: (u32, u32) = (100, 1000);

/// The Google type a file of this type converts to, for reading and on upload.
fn google_type(mime_type: &str) -> Option<&'static str> {
    match mime_type {
        "text/plain"
        | "text/markdown"
        | "text/html"
        | "text/rtf"
        | "application/rtf"
        | "application/msword"
        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        | "application/vnd.oasis.opendocument.text"
        | "application/x-vnd.oasis.opendocument.text" => Some(DOCUMENT),
        "text/csv"
        | "text/tab-separated-values"
        | "application/vnd.ms-excel"
        | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        | "application/vnd.oasis.opendocument.spreadsheet" => Some(SPREADSHEET),
        "application/vnd.ms-powerpoint"
        | "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        | "application/vnd.oasis.opendocument.presentation" => Some(PRESENTATION),
        _ => None,
    }
}

/// Files only Google can turn into text: `read_file_content` converts a
/// temporary copy. PDFs and images go through its OCR.
fn converts_for_reading(mime_type: &str) -> Option<&'static str> {
    match mime_type {
        "application/pdf" | "image/png" | "image/jpeg" | "image/jpg" => Some(DOCUMENT),
        _ if mime_type.starts_with("text/") => None,
        _ => google_type(mime_type),
    }
}

fn export_type(mime_type: &str) -> Option<&'static str> {
    match mime_type {
        DOCUMENT => Some("text/markdown"),
        SPREADSHEET => Some("text/csv"),
        PRESENTATION => Some("text/plain"),
        _ => None,
    }
}

fn is_text(mime_type: &str) -> bool {
    mime_type.starts_with("text/")
        || matches!(
            mime_type,
            "application/json" | "application/xml" | "application/javascript"
        )
}

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "copy_file"
            | "create_file"
            | "download_file_content"
            | "edit_google_doc"
            | "get_file_metadata"
            | "get_file_permissions"
            | "list_files"
            | "list_recent_files"
            | "list_shared_drives"
            | "read_file_content"
            | "restore_file"
            | "search_files"
            | "trash_file"
            | "update_file"
    )
}

/// What a tool does to the user's Drive, for its MCP annotations.
#[derive(Clone, Copy, PartialEq)]
enum Effect {
    Reads,
    Adds,
    /// Changes or removes what's already there.
    Destroys,
}
use Effect::{Adds, Destroys, Reads};

fn tool(name: &str, title: &str, effect: Effect, description: &str, input: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": effect == Reads,
            "destructiveHint": effect == Destroys,
            "openWorldHint": true,
        },
    })
}

fn file_id_schema() -> Value {
    json!({"type": "string", "description": "The ID of the Drive file."})
}

fn corpora_schema() -> Value {
    json!({"type": "string", "description": "Where to look: allDrives (default: My Drive, shared with me, and every shared drive), user (My Drive and shared with me), drive (one shared drive, with driveId), or domain."})
}

fn drive_id_schema() -> Value {
    json!({"type": "string", "description": "A shared drive's ID, from list_shared_drives. Implies corpora drive."})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "copy_file",
            "Copy file",
            Adds,
            "Copy a Drive file. Without a title the copy is named 'Copy of {title}'. Returns the new file.",
            json!({"type": "object", "required": ["fileId"], "properties": {
                "fileId": file_id_schema(),
                "title": {"type": "string", "description": "Title of the copy."},
                "parentId": {"type": "string", "description": "Folder for the copy. Without it, the original's folder when the user can write there."},
            }}),
        ),
        tool(
            "create_file",
            "Create file",
            Adds,
            "Create a Drive file or folder, with up to 5 MB of content. Set contentMimeType to a Google type (application/vnd.google-apps.document, .spreadsheet, .presentation, .folder) to create one empty. With content, contentMimeType is required, and text, Word, Excel, and PowerPoint content converts to the Google type unless disableConversionToGoogleType is true. Returns the new file.",
            json!({"type": "object", "required": ["title"], "properties": {
                "title": {"type": "string", "description": "The file's title."},
                "parentId": {"type": "string", "description": "The parent folder's ID."},
                "contentMimeType": {"type": "string", "description": "MIME type of the content, or the Google type to create."},
                "textContent": {"type": "string", "description": "UTF-8 content. Don't set with base64Content."},
                "base64Content": {"type": "string", "description": "Base64 content. Don't set with textContent."},
                "disableConversionToGoogleType": {"type": "boolean", "description": "Keep contentMimeType instead of converting to a Google type."},
                "inheritedPermissionsDisabled": {"type": "boolean", "description": "For a folder: only people added directly get access."},
            }}),
        ),
        tool(
            "download_file_content",
            "Download file content",
            Reads,
            "Download up to 10 MB of a Drive file as base64. Google Docs, Sheets, and Slides export to exportMimeType, by default text/plain or text/csv. For text to read, use read_file_content.",
            json!({"type": "object", "required": ["fileId"], "properties": {
                "fileId": file_id_schema(),
                "exportMimeType": {"type": "string", "description": "For Google types only: the MIME type to export to."},
                "revisionId": {"type": "string", "description": "A revision to download, for files that aren't Google types. Default is the latest."},
            }}),
        ),
        tool(
            "edit_google_doc",
            "Edit Google Doc",
            Destroys,
            "Edit a Google Doc in place through the Docs API: replace text and append to the end, keeping formatting and comments. Reports the occurrences changed for each replacement, and fails if nothing matched and nothing was appended, so a success always means the document changed. find matches the document's plain text, not the Markdown read_file_content shows: no ** or #. A replacement takes the formatting of the text it starts on. Replacements run in order, across all tabs; appendText goes at the end of the first tab. Only for Google Docs; other files take update_file.",
            json!({"type": "object", "required": ["fileId"], "properties": {
                "fileId": file_id_schema(),
                "replacements": {"type": "array", "description": "Find and replace, every occurrence.", "items": {
                    "type": "object", "required": ["find", "replaceWith"], "properties": {
                        "find": {"type": "string", "description": "The text to find."},
                        "replaceWith": {"type": "string", "description": "What replaces it. Empty deletes it."},
                        "matchCase": {"type": "boolean", "description": "Match case exactly. Default true."},
                    },
                }},
                "appendText": {"type": "string", "description": "Text to add at the end of the document."},
            }}),
        ),
        tool(
            "get_file_metadata",
            "Get file metadata",
            Reads,
            "Get a Drive file's metadata. If the file isn't found, try search_files.",
            json!({"type": "object", "required": ["fileId"], "properties": {"fileId": file_id_schema()}}),
        ),
        tool(
            "get_file_permissions",
            "Get file permissions",
            Reads,
            "List who has access to a Drive file, up to 100 entries.",
            json!({"type": "object", "required": ["fileId"], "properties": {"fileId": file_id_schema()}}),
        ),
        tool(
            "list_files",
            "List files",
            Reads,
            "Enumerate the user's whole Drive, folders included, no query needed. Up to 1000 files a page, default 100. Keep passing nextPageToken back as pageToken until it's gone: a short or empty page isn't the end. incompleteSearch true means Google left results out, so go through corpora user and then each drive from list_shared_drives. Trash is left out unless includeTrashed is true.",
            json!({"type": "object", "properties": {
                "corpora": corpora_schema(),
                "driveId": drive_id_schema(),
                "includeTrashed": {"type": "boolean", "description": "Include trashed files."},
                "pageSize": {"type": "integer", "description": "Files per page, up to 1000."},
                "pageToken": {"type": "string", "description": "nextPageToken from the last page."},
            }}),
        ),
        tool(
            "list_recent_files",
            "List recent files",
            Reads,
            "List the user's recent Drive files. orderBy is recency (default), lastModified, or lastModifiedByMe. Default page size is 10; pass nextPageToken back as pageToken for more.",
            json!({"type": "object", "properties": {
                "orderBy": {"type": "string", "description": "recency, lastModified, or lastModifiedByMe."},
                "pageSize": {"type": "integer", "description": "Files per page, up to 100."},
                "pageToken": {"type": "string", "description": "nextPageToken from the last page."},
            }}),
        ),
        tool(
            "list_shared_drives",
            "List shared drives",
            Reads,
            "List the shared drives the user is in, up to 100 a page, to go through them one at a time with corpora drive when a search comes back with incompleteSearch true. Pass nextPageToken back as pageToken for more.",
            json!({"type": "object", "properties": {
                "pageSize": {"type": "integer", "description": "Drives per page, up to 100."},
                "pageToken": {"type": "string", "description": "nextPageToken from the last page."},
            }}),
        ),
        tool(
            "read_file_content",
            "Read file content",
            Reads,
            "Read a Drive file as text, up to 1 MB. Google Docs come back as Markdown with each image as [image], Slides as text, and Sheets as CSV of the first sheet only. Text files come back as they are. PDF, Word, Excel, PowerPoint, OpenDocument, and image files are read through Google's own conversion and OCR on a temporary copy in the user's Drive, deleted right after; download_file_content takes the file as it is. includeComments adds comment threads, for Google types. Get fileId from search_files or list_recent_files.",
            json!({"type": "object", "required": ["fileId"], "properties": {
                "fileId": file_id_schema(),
                "includeComments": {"type": "boolean", "description": "Include comment threads."},
            }}),
        ),
        tool(
            "restore_file",
            "Restore file",
            Adds,
            "Take a file back out of the trash, to where it was. Only works before Google permanently deletes it, 30 days after trashing.",
            json!({"type": "object", "required": ["fileId"], "properties": {"fileId": file_id_schema()}}),
        ),
        tool(
            "search_files",
            "Search files",
            Reads,
            "Search the user's whole Drive, shared drives included, with the Drive API's query syntax. Terms: name, fullText, mimeType, modifiedTime, viewedByMeTime, createdTime, trashed, starred, parents, owners, writers, readers, sharedWithMe. fullText covers a file's name, description, and content, and matches whole words, not parts of words; for an exact phrase, put double quotes inside the single quotes. Strings are single-quoted, with \\' for a quote; dates are RFC 3339. Examples: name contains 'budget' and mimeType = 'application/vnd.google-apps.spreadsheet'; fullText contains 'rollout'; fullText contains '\"launch plan\"'; '1234567' in parents; 'me' in owners; sharedWithMe = true; modifiedTime > '2026-01-01T00:00:00Z'. Trashed files are left out unless the query mentions trashed. A recent edit can take minutes to reach fullText. incompleteSearch true means Google left results out: narrow with corpora user, or drive with each driveId from list_shared_drives. Default page size is 10; pass nextPageToken back as pageToken for more.",
            json!({"type": "object", "required": ["query"], "properties": {
                "query": {"type": "string", "description": "The Drive API query."},
                "corpora": corpora_schema(),
                "driveId": drive_id_schema(),
                "pageSize": {"type": "integer", "description": "Files per page, up to 100."},
                "pageToken": {"type": "string", "description": "nextPageToken from the last page."},
            }}),
        ),
        tool(
            "trash_file",
            "Trash file",
            Destroys,
            "Move a file to the trash. It isn't deleted: restore_file brings it back for 30 days, then Google deletes it permanently. Google allows this only for a file's owner, or an organizer or file organizer of its shared drive; anyone else gets a permission error, even with edit access. Trashing a folder trashes what's in it, and restoring it brings that back.",
            json!({"type": "object", "required": ["fileId"], "properties": {"fileId": file_id_schema()}}),
        ),
        tool(
            "update_file",
            "Update file",
            Destroys,
            "Change a Drive file: rename it (title), set its description, move it (parentId), or replace its whole content with up to 5 MB (textContent or base64Content, with contentMimeType). Replacing content overwrites the file. On a Google Doc, Markdown or plain text becomes the new body, and on a Sheet, CSV replaces it; the file stays a Doc or Sheet, comments stay listed but lose the text they were on, so for a small change to a Doc use edit_google_doc. On any other file, contentMimeType becomes the file's type. Returns the updated file.",
            json!({"type": "object", "required": ["fileId"], "properties": {
                "fileId": file_id_schema(),
                "title": {"type": "string", "description": "The new title."},
                "description": {"type": "string", "description": "The new description. Empty clears it."},
                "parentId": {"type": "string", "description": "The folder to move the file to."},
                "contentMimeType": {"type": "string", "description": "MIME type of the content."},
                "textContent": {"type": "string", "description": "UTF-8 content. Don't set with base64Content."},
                "base64Content": {"type": "string", "description": "Base64 content. Don't set with textContent."},
            }}),
        ),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileArgs {
    file_id: String,
    #[serde(default)]
    include_comments: bool,
    export_mime_type: Option<String>,
    revision_id: Option<String>,
    title: Option<String>,
    parent_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListArgs {
    query: Option<String>,
    order_by: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
    corpora: Option<String>,
    drive_id: Option<String>,
    #[serde(default)]
    include_trashed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditArgs {
    file_id: String,
    #[serde(default)]
    replacements: Vec<Replacement>,
    append_text: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Replacement {
    find: String,
    replace_with: String,
    match_case: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateArgs {
    file_id: String,
    title: Option<String>,
    description: Option<String>,
    parent_id: Option<String>,
    content_mime_type: Option<String>,
    text_content: Option<String>,
    base64_content: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateArgs {
    title: String,
    parent_id: Option<String>,
    content_mime_type: Option<String>,
    text_content: Option<String>,
    base64_content: Option<String>,
    #[serde(default)]
    disable_conversion_to_google_type: bool,
    inherited_permissions_disabled: Option<bool>,
}

fn arguments<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

/// Drive's file resource, in the field names Google's MCP server uses.
fn file(raw: &Value) -> Value {
    let mut file = serde_json::Map::new();
    for (from, to) in [
        ("id", "id"),
        ("name", "title"),
        ("mimeType", "mimeType"),
        ("description", "description"),
        ("createdTime", "createdTime"),
        ("modifiedTime", "modifiedTime"),
        ("viewedByMeTime", "viewedByMeTime"),
        ("sharedWithMeTime", "sharedWithMeTime"),
        ("starred", "starred"),
        ("trashed", "trashed"),
        ("size", "fileSize"),
        ("fileExtension", "fileExtension"),
        ("webViewLink", "viewUrl"),
        ("driveId", "sharedDriveId"),
        ("writersCanShare", "writersCanShare"),
        ("capabilities", "capabilities"),
        ("shortcutDetails", "shortcutDetails"),
    ] {
        if let Some(value) = raw.get(from) {
            file.insert(to.to_owned(), value.clone());
        }
    }
    if let Some(owner) = raw["owners"][0].get("emailAddress") {
        file.insert("owner".to_owned(), owner.clone());
    }
    if let Some(parent) = raw["parents"].get(0) {
        file.insert("parentId".to_owned(), parent.clone());
    }
    Value::Object(file)
}

fn order_by(requested: Option<&str>) -> &'static str {
    match requested {
        Some("lastModified") => "modifiedTime desc",
        Some("lastModifiedByMe") => "modifiedByMeTime desc",
        _ => "recency desc",
    }
}

fn search_query(query: &str) -> Result<String, ToolError> {
    if query.trim().is_empty() {
        return Err(ToolError::Failed("query is empty".to_owned()));
    }
    if query.contains("trashed") {
        Ok(query.to_owned())
    } else {
        Ok(format!("({query}) and trashed = false"))
    }
}

/// The corpus a search or listing runs over: the whole Drive unless the caller
/// narrows it.
fn corpus(args: &ListArgs) -> Result<Vec<(&'static str, &str)>, ToolError> {
    let corpora = args.corpora.as_deref().filter(|value| !value.is_empty());
    let drive_id = args.drive_id.as_deref().filter(|value| !value.is_empty());
    match (corpora, drive_id) {
        (None | Some("drive"), Some(drive_id)) => {
            Ok(vec![("corpora", "drive"), ("driveId", drive_id)])
        }
        (None, None) => Ok(vec![("corpora", "allDrives")]),
        (Some("drive"), None) => Err(ToolError::Failed(
            "corpora drive needs a driveId, from list_shared_drives".to_owned(),
        )),
        (Some(_), Some(_)) => Err(ToolError::Failed(
            "driveId only goes with corpora drive".to_owned(),
        )),
        (Some(corpora @ ("user" | "allDrives" | "domain")), None) => Ok(vec![("corpora", corpora)]),
        (Some(_), None) => Err(ToolError::Failed(
            "corpora is user, drive, allDrives, or domain".to_owned(),
        )),
    }
}

async fn list_page(
    api: &dyn DriveApi,
    token: &str,
    args: &ListArgs,
    (default_size, max_size): (u32, u32),
    extra: &[(&str, &str)],
) -> Result<Value, ToolError> {
    let page_size = args
        .page_size
        .unwrap_or(default_size)
        .clamp(1, max_size)
        .to_string();
    let fields = format!("nextPageToken,incompleteSearch,files({FILE_FIELDS})");
    let mut query = vec![
        ("fields", fields.as_str()),
        ("pageSize", page_size.as_str()),
        ALL_DRIVES,
        ("includeItemsFromAllDrives", "true"),
    ];
    query.extend_from_slice(extra);
    if let Some(page_token) = args.page_token.as_deref() {
        query.push(("pageToken", page_token));
    }
    let raw = api.get_json(token, &["files"], &query).await?;
    let files: Vec<Value> = raw["files"]
        .as_array()
        .map(|files| files.iter().map(file).collect())
        .unwrap_or_default();
    let mut result = json!({"files": files});
    if let Some(next) = raw.get("nextPageToken") {
        result["nextPageToken"] = next.clone();
    }
    if let Some(incomplete) = raw.get("incompleteSearch") {
        result["incompleteSearch"] = incomplete.clone();
    }
    Ok(result)
}

/// The file's id, name, and type, through a shortcut to what it points at.
async fn resolve(
    api: &dyn DriveApi,
    token: &str,
    file_id: &str,
) -> Result<(String, Value), ToolError> {
    const FIELDS: &str = "id,name,mimeType,webViewLink,driveId,shortcutDetails(targetId)";
    let query = [("fields", FIELDS), ALL_DRIVES];
    let meta = api.get_json(token, &["files", file_id], &query).await?;
    if meta["mimeType"] == SHORTCUT
        && let Some(target) = meta["shortcutDetails"]["targetId"].as_str()
    {
        let target = target.to_owned();
        let meta = api.get_json(token, &["files", &target], &query).await?;
        return Ok((target, meta));
    }
    Ok((file_id.to_owned(), meta))
}

async fn export_text(
    api: &dyn DriveApi,
    token: &str,
    file_id: &str,
    google_mime_type: &str,
) -> Result<(String, bool), RestError> {
    let export = export_type(google_mime_type).unwrap_or("text/plain");
    let download = api
        .download(
            token,
            &["files", file_id, "export"],
            &[("mimeType", export)],
            MAX_TEXT_BYTES,
        )
        .await?;
    let text = String::from_utf8_lossy(&download.bytes);
    if export == "text/markdown" {
        return Ok(without_image_data(&text, download.truncated));
    }
    Ok((text.into_owned(), download.truncated))
}

/// Google's Markdown export carries every image as base64, in a reference at
/// the end: up to the whole 1 MB of a read, none of it text. Each image becomes
/// `[image]`. A cut that landed in that base64 lost no text.
fn without_image_data(markdown: &str, truncated: bool) -> (String, bool) {
    let mut text = String::with_capacity(markdown.len());
    let mut had_data = false;
    let mut cut_in_image = false;
    for line in markdown.split_inclusive('\n') {
        if is_image_definition(line) {
            had_data = true;
            cut_in_image = truncated && !line.ends_with('\n');
        } else {
            push_with_image_placeholders(&mut text, line);
        }
    }
    if had_data {
        text.truncate(text.trim_end().len());
        text.push('\n');
    }
    (text, truncated && !cut_in_image)
}

/// `[image12]: <data:image/png;base64,...`
fn is_image_definition(line: &str) -> bool {
    line.strip_prefix("[image")
        .and_then(|rest| rest.split_once("]: <data:image/"))
        .is_some_and(|(number, _)| is_image_number(number))
}

fn is_image_number(number: &str) -> bool {
    !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn push_with_image_placeholders(text: &mut String, mut line: &str) {
    const REFERENCE: &str = "![][image";
    while let Some(start) = line.find(REFERENCE) {
        let rest = &line[start + REFERENCE.len()..];
        match rest.split_once(']') {
            Some((number, after)) if is_image_number(number) => {
                text.push_str(&line[..start]);
                text.push_str("[image]");
                line = after;
            }
            _ => {
                text.push_str(&line[..start + REFERENCE.len()]);
                line = rest;
            }
        }
    }
    text.push_str(line);
}

/// Google converts a copy, Connect exports its text and deletes it. The copy
/// goes in the user's root, not the file's folder, so nobody who shares that
/// folder sees it come and go.
async fn converted_text(
    api: &dyn DriveApi,
    token: &str,
    file_id: &str,
    target: &str,
) -> Result<(String, bool), RestError> {
    let copy = api
        .post_json(
            token,
            &["files", file_id, "copy"],
            &[("fields", "id"), ALL_DRIVES],
            &json!({
                "name": "Macro Connect temporary copy",
                "mimeType": target,
                "parents": ["root"],
            }),
        )
        .await?;
    let copy_id = copy["id"].as_str().ok_or(TRANSPORT)?;
    let text = export_text(api, token, copy_id, target).await;
    if let Err(error) = api.delete(token, &["files", copy_id]).await {
        tracing::warn!(?error, "couldn't delete a temporary Drive copy");
    }
    text
}

async fn comment_threads(
    api: &dyn DriveApi,
    token: &str,
    file_id: &str,
) -> Result<Value, ToolError> {
    let raw = api
        .get_json(
            token,
            &["files", file_id, "comments"],
            &[
                ("pageSize", "100"),
                (
                    "fields",
                    "comments(id,content,resolved,createdTime,quotedFileContent(value),author(displayName),replies(content,action,createdTime,author(displayName)))",
                ),
            ],
        )
        .await?;
    Ok(raw["comments"].clone())
}

async fn read_file_content(
    api: &dyn DriveApi,
    token: &str,
    args: FileArgs,
) -> Result<Value, ToolError> {
    let (file_id, meta) = resolve(api, token, &args.file_id).await?;
    let mime_type = meta["mimeType"].as_str().unwrap_or_default();
    let native = export_type(mime_type).is_some();
    let (text, truncated) = if native {
        export_text(api, token, &file_id, mime_type).await?
    } else if is_text(mime_type) {
        let download = api
            .download(
                token,
                &["files", &file_id],
                &[("alt", "media"), ALL_DRIVES],
                MAX_TEXT_BYTES,
            )
            .await?;
        (
            String::from_utf8_lossy(&download.bytes).into_owned(),
            download.truncated,
        )
    } else if let Some(target) = converts_for_reading(mime_type) {
        converted_text(api, token, &file_id, target).await?
    } else if mime_type == FOLDER {
        return Err(ToolError::Failed(format!(
            "This is a folder. List it with search_files: '{file_id}' in parents"
        )));
    } else {
        return Err(ToolError::Failed(format!(
            "Can't read {mime_type} as text. download_file_content gets the file as it is."
        )));
    };
    let mut result = json!({
        "title": meta["name"],
        "viewUrl": meta["webViewLink"],
        "fileContent": text,
        "truncated": truncated,
    });
    if let Some(drive) = meta.get("driveId") {
        result["sharedDriveId"] = drive.clone();
    }
    if mime_type == SPREADSHEET {
        result["firstSheetOnly"] = json!(true);
    }
    if args.include_comments {
        if native {
            result["commentThreads"] = comment_threads(api, token, &file_id).await?;
        } else {
            result["commentsNotSupported"] = json!(true);
        }
    }
    Ok(result)
}

async fn download_file_content(
    api: &dyn DriveApi,
    token: &str,
    args: FileArgs,
) -> Result<Value, ToolError> {
    let (file_id, meta) = resolve(api, token, &args.file_id).await?;
    let mime_type = meta["mimeType"].as_str().unwrap_or_default();
    let (download, content_type) = if mime_type.starts_with("application/vnd.google-apps.") {
        if args.revision_id.is_some() {
            return Err(ToolError::Failed(
                "revisionId isn't supported for Google types".to_owned(),
            ));
        }
        let export = args
            .export_mime_type
            .as_deref()
            .unwrap_or(if mime_type == SPREADSHEET {
                "text/csv"
            } else {
                "text/plain"
            })
            .to_owned();
        let download = api
            .download(
                token,
                &["files", &file_id, "export"],
                &[("mimeType", &export)],
                MAX_DOWNLOAD_BYTES,
            )
            .await?;
        (download, export)
    } else {
        let segments: Vec<&str> = match args.revision_id.as_deref() {
            Some(revision) => vec!["files", &file_id, "revisions", revision],
            None => vec!["files", &file_id],
        };
        let download = api
            .download(
                token,
                &segments,
                &[("alt", "media"), ALL_DRIVES],
                MAX_DOWNLOAD_BYTES,
            )
            .await?;
        (download, mime_type.to_owned())
    };
    if download.truncated {
        return Err(ToolError::Failed(
            "The file is over this tool's 10 MB limit".to_owned(),
        ));
    }
    Ok(json!({
        "title": meta["name"],
        "mimeType": content_type,
        "content": STANDARD.encode(&download.bytes),
    }))
}

async fn copy_file(api: &dyn DriveApi, token: &str, args: FileArgs) -> Result<Value, ToolError> {
    let mut body = json!({});
    if let Some(title) = args.title.filter(|title| !title.is_empty()) {
        body["name"] = json!(title);
    }
    if let Some(parent) = args.parent_id.filter(|parent| !parent.is_empty()) {
        body["parents"] = json!([parent]);
    }
    let raw = api
        .post_json(
            token,
            &["files", &args.file_id, "copy"],
            &[("fields", FILE_FIELDS), ALL_DRIVES],
            &body,
        )
        .await?;
    Ok(file(&raw))
}

fn content_bytes(text: Option<String>, base64: Option<&str>) -> Result<Option<Vec<u8>>, ToolError> {
    match (text, base64) {
        (Some(_), Some(_)) => Err(ToolError::Failed(
            "Set textContent or base64Content, not both".to_owned(),
        )),
        (Some(text), None) => Ok(Some(text.into_bytes())),
        (None, Some(encoded)) => STANDARD
            .decode(encoded)
            .map(Some)
            .map_err(|_| ToolError::Failed("base64Content isn't base64".to_owned())),
        (None, None) => Ok(None),
    }
}

fn check_upload(content: &[u8], content_type: &str, tool: &str) -> Result<(), ToolError> {
    if content.len() > MAX_UPLOAD_BYTES {
        return Err(ToolError::Failed(format!(
            "{tool} takes at most 5 MB of content"
        )));
    }
    if content_type.contains(['\r', '\n']) {
        return Err(ToolError::Failed("Invalid contentMimeType".to_owned()));
    }
    Ok(())
}

async fn create_file(
    api: &dyn DriveApi,
    token: &str,
    args: CreateArgs,
) -> Result<Value, ToolError> {
    let content = content_bytes(args.text_content, args.base64_content.as_deref())?;
    let mut metadata = json!({"name": args.title});
    if let Some(parent) = args.parent_id {
        metadata["parents"] = json!([parent]);
    }
    if let Some(disabled) = args.inherited_permissions_disabled {
        metadata["inheritedPermissionsDisabled"] = json!(disabled);
    }
    let query = [("fields", FILE_FIELDS), ALL_DRIVES];
    let raw = match content {
        None => {
            if let Some(mime_type) = args.content_mime_type {
                metadata["mimeType"] = json!(mime_type);
            }
            api.post_json(token, &["files"], &query, &metadata).await?
        }
        Some(content) => {
            let Some(content_type) = args.content_mime_type else {
                return Err(ToolError::Failed(
                    "contentMimeType is required with content".to_owned(),
                ));
            };
            check_upload(&content, &content_type, "create_file")?;
            let target = google_type(&content_type)
                .filter(|_| !args.disable_conversion_to_google_type)
                .unwrap_or(&content_type);
            metadata["mimeType"] = json!(target);
            api.upload(token, &query, &metadata, &content_type, &content)
                .await?
        }
    };
    Ok(file(&raw))
}

async fn edit_google_doc(
    api: &dyn DriveApi,
    token: &str,
    args: EditArgs,
) -> Result<Value, ToolError> {
    let append = args.append_text.filter(|text| !text.is_empty());
    if args.replacements.is_empty() && append.is_none() {
        return Err(ToolError::Failed(
            "Give replacements, appendText, or both".to_owned(),
        ));
    }
    if args.replacements.iter().any(|edit| edit.find.is_empty()) {
        return Err(ToolError::Failed(
            "A replacement's find is empty".to_owned(),
        ));
    }
    let (file_id, meta) = resolve(api, token, &args.file_id).await?;
    let mime_type = meta["mimeType"].as_str().unwrap_or_default();
    if mime_type != DOCUMENT {
        return Err(ToolError::Failed(format!(
            "This is {mime_type}, not a Google Doc. update_file replaces the content of other files."
        )));
    }
    let mut requests: Vec<Value> = args
        .replacements
        .iter()
        .map(|edit| {
            json!({"replaceAllText": {
                "containsText": {"text": edit.find, "matchCase": edit.match_case.unwrap_or(true)},
                "replaceText": edit.replace_with,
            }})
        })
        .collect();
    if let Some(text) = &append {
        requests.push(json!({"insertText": {"text": text, "endOfSegmentLocation": {}}}));
    }
    let raw = api
        .docs_batch_update(token, &file_id, &json!({"requests": requests}))
        .await?;
    // Docs leaves the count out of a reply that matched nothing.
    let replacements: Vec<Value> = args
        .replacements
        .iter()
        .enumerate()
        .map(|(index, edit)| {
            let count = raw["replies"][index]["replaceAllText"]["occurrencesChanged"]
                .as_u64()
                .unwrap_or(0);
            json!({"find": edit.find, "occurrencesChanged": count})
        })
        .collect();
    let changed: u64 = replacements
        .iter()
        .filter_map(|edit| edit["occurrencesChanged"].as_u64())
        .sum();
    if changed == 0 && append.is_none() {
        return Err(ToolError::Failed(
            "Nothing changed: no find text matched the document. Read it with read_file_content and match its plain text.".to_owned(),
        ));
    }
    Ok(json!({
        "id": file_id,
        "title": meta["name"],
        "viewUrl": meta["webViewLink"],
        "occurrencesChanged": changed,
        "replacements": replacements,
        "appended": append.is_some(),
    }))
}

async fn update_file(
    api: &dyn DriveApi,
    token: &str,
    args: UpdateArgs,
) -> Result<Value, ToolError> {
    let content = content_bytes(args.text_content, args.base64_content.as_deref())?;
    let parent = args.parent_id.filter(|parent| !parent.is_empty());
    let title = args.title.filter(|title| !title.is_empty());
    if content.is_none() && parent.is_none() && title.is_none() && args.description.is_none() {
        return Err(ToolError::Failed(
            "Nothing to update: give title, description, parentId, or content".to_owned(),
        ));
    }
    let mut metadata = json!({});
    if let Some(title) = title {
        metadata["name"] = json!(title);
    }
    if let Some(description) = args.description {
        metadata["description"] = json!(description);
    }
    let upload = match content {
        Some(content) => {
            let Some(content_type) = args.content_mime_type else {
                return Err(ToolError::Failed(
                    "contentMimeType is required with content".to_owned(),
                ));
            };
            check_upload(&content, &content_type, "update_file")?;
            Some((content_type, content))
        }
        None => None,
    };
    // Content goes to what a shortcut points at; a shortcut has none of its own.
    let file_id = if upload.is_some() {
        resolve(api, token, &args.file_id).await?.0
    } else {
        args.file_id
    };
    let old_parents = match &parent {
        Some(_) => {
            let raw = api
                .get_json(
                    token,
                    &["files", &file_id],
                    &[("fields", "parents"), ALL_DRIVES],
                )
                .await?;
            raw["parents"]
                .as_array()
                .map(|parents| {
                    let parents: Vec<&str> = parents.iter().filter_map(Value::as_str).collect();
                    parents.join(",")
                })
                .unwrap_or_default()
        }
        None => String::new(),
    };
    let mut query = vec![("fields", FILE_FIELDS), ALL_DRIVES];
    if let Some(parent) = &parent {
        query.push(("addParents", parent));
        query.push(("removeParents", &old_parents));
    }
    let raw = match &upload {
        Some((content_type, content)) => {
            api.update_content(token, &file_id, &query, &metadata, content_type, content)
                .await?
        }
        None => {
            api.patch_json(token, &["files", &file_id], &query, &metadata)
                .await?
        }
    };
    Ok(file(&raw))
}

async fn set_trashed(
    api: &dyn DriveApi,
    token: &str,
    args: FileArgs,
    trashed: bool,
) -> Result<Value, ToolError> {
    let raw = api
        .patch_json(
            token,
            &["files", &args.file_id],
            &[("fields", FILE_FIELDS), ALL_DRIVES],
            &json!({"trashed": trashed}),
        )
        .await?;
    Ok(file(&raw))
}

pub async fn call(
    api: &dyn DriveApi,
    token: &str,
    name: &str,
    args: &Value,
) -> Result<Value, ToolError> {
    match name {
        "copy_file" => copy_file(api, token, arguments(args)?).await,
        "create_file" => create_file(api, token, arguments(args)?).await,
        "download_file_content" => download_file_content(api, token, arguments(args)?).await,
        "edit_google_doc" => edit_google_doc(api, token, arguments(args)?).await,
        "update_file" => update_file(api, token, arguments(args)?).await,
        "trash_file" => set_trashed(api, token, arguments(args)?, true).await,
        "restore_file" => set_trashed(api, token, arguments(args)?, false).await,
        "read_file_content" => read_file_content(api, token, arguments(args)?).await,
        "get_file_metadata" => {
            let args: FileArgs = arguments(args)?;
            let raw = api
                .get_json(
                    token,
                    &["files", &args.file_id],
                    &[("fields", FILE_FIELDS), ALL_DRIVES],
                )
                .await?;
            Ok(file(&raw))
        }
        "get_file_permissions" => {
            let args: FileArgs = arguments(args)?;
            let raw = api
                .get_json(
                    token,
                    &["files", &args.file_id, "permissions"],
                    &[
                        ("pageSize", "100"),
                        (
                            "fields",
                            "nextPageToken,permissions(id,type,role,emailAddress,domain,displayName,expirationTime,deleted)",
                        ),
                        ALL_DRIVES,
                    ],
                )
                .await?;
            Ok(json!({
                "permissions": raw["permissions"],
                "truncated": raw.get("nextPageToken").is_some(),
            }))
        }
        "list_files" => {
            let args: ListArgs = arguments(args)?;
            let mut extra = corpus(&args)?;
            if !args.include_trashed {
                extra.push(("q", "trashed = false"));
            }
            list_page(api, token, &args, LIST_PAGE, &extra).await
        }
        "list_recent_files" => {
            let args: ListArgs = arguments(args)?;
            let order = order_by(args.order_by.as_deref());
            let extra = [("q", "trashed = false"), ("orderBy", order)];
            list_page(api, token, &args, SEARCH_PAGE, &extra).await
        }
        "list_shared_drives" => {
            let args: ListArgs = arguments(args)?;
            let page_size = args.page_size.unwrap_or(100).clamp(1, 100).to_string();
            let mut query = vec![
                ("pageSize", page_size.as_str()),
                ("fields", "nextPageToken,drives(id,name)"),
            ];
            if let Some(page_token) = args.page_token.as_deref() {
                query.push(("pageToken", page_token));
            }
            let raw = api.get_json(token, &["drives"], &query).await?;
            let mut result = json!({"drives": raw.get("drives").cloned().unwrap_or(json!([]))});
            if let Some(next) = raw.get("nextPageToken") {
                result["nextPageToken"] = next.clone();
            }
            Ok(result)
        }
        "search_files" => {
            let args: ListArgs = arguments(args)?;
            let q = search_query(args.query.as_deref().unwrap_or_default())?;
            let mut extra = corpus(&args)?;
            extra.push(("q", q.as_str()));
            list_page(api, token, &args, SEARCH_PAGE, &extra).await
        }
        _ => Err(ToolError::Failed("Unknown tool".to_owned())),
    }
}

#[cfg(test)]
mod test;
