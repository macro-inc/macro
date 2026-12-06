//! API-connector mode: the Google Drive v3 and Docs v1 endpoints Connect's
//! `google_drive` connector calls, over a few synthetic files. `fields` is
//! not honoured: every response carries every field the mock has, and its file
//! list is also what `google_forms` lists forms from. Also the
//! one read each that the `google_tasks`, `google_meet`, `youtube`, `slack`,
//! and `highlevel` connectors make in the shared scenarios, and the `autodesk`
//! connector's reads (`aps`).

use std::collections::BTreeMap;

use axum::{http::header, response::Response};
use serde_json::{Value, json};

use super::{
    aps,
    http::{self, Incoming, param},
    mcp::Bearer,
    state::State,
};

const FOLDER: &str = "application/vnd.google-apps.folder";
const DOCUMENT: &str = "application/vnd.google-apps.document";
const GOOGLE_TYPE_PREFIX: &str = "application/vnd.google-apps.";

const TIMESTAMP: &str = "2026-01-01T00:00:00.000Z";
const OWNER: &str = "owner@example.com";

struct File {
    name: String,
    mime_type: String,
    parents: Vec<String>,
    trashed: bool,
    content: Vec<u8>,
}

pub(crate) struct Drive {
    origin: String,
    files: BTreeMap<String, File>,
    created: u32,
}

/// A Drive error, in Google's envelope.
struct DriveError {
    status: u16,
    reason: &'static str,
    message: String,
}

impl DriveError {
    fn not_found(file_id: &str) -> Self {
        Self {
            status: 404,
            reason: "notFound",
            message: format!("File not found: {file_id}."),
        }
    }

    fn bad_request(message: &str) -> Self {
        Self {
            status: 400,
            reason: "badRequest",
            message: message.to_owned(),
        }
    }

    fn response(&self) -> Response {
        http::json(
            self.status,
            &json!({"error": {
                "code": self.status,
                "message": self.message,
                "errors": [{"domain": "global", "reason": self.reason, "message": self.message}],
            }}),
        )
    }
}

impl State {
    /// The Drive API, behind the same bearer and rate-limit rules as MCP.
    pub fn drive(&mut self, request: &Incoming) -> Response {
        // A signed download URL carries its own signature, as S3's does.
        if request.path.starts_with(aps::SIGNED_PREFIX) {
            return aps::signed(&request.path);
        }
        let token = match self.bearer(request) {
            Bearer::Valid(token) => token,
            Bearer::Missing | Bearer::Rejected => return self.expired_token(),
        };
        if let Some(limited) = self.rate_limit(&token) {
            return limited;
        }
        self.recorded.api_calls += 1;
        self.drive
            .respond(request)
            .unwrap_or_else(|error| error.response())
    }
}

impl Drive {
    pub fn new(origin: &str) -> Self {
        let file = |name: &str, mime_type: &str, parents: &[&str], content: &str| File {
            name: name.to_owned(),
            mime_type: mime_type.to_owned(),
            parents: parents.iter().map(|&parent| parent.to_owned()).collect(),
            trashed: false,
            content: content.as_bytes().to_vec(),
        };
        let files = [
            ("mock-folder-1", file("Mock folder", FOLDER, &["root"], "")),
            (
                "mock-doc-1",
                file(
                    "Mock launch plan",
                    DOCUMENT,
                    &["mock-folder-1"],
                    "Mock launch plan\n\nSynthetic document content.\n",
                ),
            ),
            (
                "mock-text-1",
                file(
                    "mock-notes.txt",
                    "text/plain",
                    &["root"],
                    "Synthetic plain text notes.\n",
                ),
            ),
        ];
        Self {
            origin: origin.to_owned(),
            files: files
                .into_iter()
                .map(|(id, file)| (id.to_owned(), file))
                .collect(),
            created: 0,
        }
    }

    fn respond(&mut self, request: &Incoming) -> Result<Response, DriveError> {
        let segments: Vec<String> = request
            .path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(http::percent_decode)
            .collect();
        let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
        if let Some(response) = aps::respond(&self.origin, request.method.as_str(), &segments) {
            return Ok(response);
        }
        let query = request.query.as_slice();
        let media = param(query, "alt") == Some("media");
        let json_body = || {
            serde_json::from_slice::<Value>(&request.body)
                .map_err(|_| DriveError::bad_request("Parse Error"))
        };
        let response = match (request.method.as_str(), segments.as_slice()) {
            ("GET", ["drive", "v3", "files"]) => http::json(200, &self.list(query)),
            ("GET", ["tasks", "v1", "users", "@me", "lists"]) => http::json(
                200,
                &json!({"kind": "tasks#taskLists", "items": [
                    {"kind": "tasks#taskList", "id": "mock-list-1", "title": "Mock tasks", "updated": TIMESTAMP},
                ]}),
            ),
            ("GET", ["youtube", "v3", "channels"]) => http::json(
                200,
                &json!({"kind": "youtube#channelListResponse", "items": [
                    {"kind": "youtube#channel", "id": "mock-channel-1", "snippet": {"title": "Mock channel"}},
                ]}),
            ),
            // Slack takes GET or a form POST for every Web API method.
            ("GET" | "POST", ["api", "conversations.list"]) => http::json(
                200,
                &json!({"ok": true, "channels": [
                    {"id": "C0MOCK00001", "name": "general", "is_channel": true, "is_member": true},
                ], "response_metadata": {"next_cursor": ""}}),
            ),
            // HighLevel's sub-account, for a Location token's `list_locations`.
            ("GET", ["locations", id]) => http::json(
                200,
                &json!({"location": {"id": id, "name": "Mock sub-account", "timezone": "UTC"}}),
            ),
            ("GET", ["v2", "conferenceRecords"]) => http::json(
                200,
                &json!({"conferenceRecords": [{
                    "name": "conferenceRecords/mock-record-1",
                    "startTime": TIMESTAMP,
                    "endTime": TIMESTAMP,
                    "expireTime": TIMESTAMP,
                    "space": "spaces/mock-space-1",
                }]}),
            ),
            ("POST", ["drive", "v3", "files"]) => {
                let id = self.create(&json_body()?, Vec::new());
                http::json(200, &self.metadata(&id)?)
            }
            ("GET", ["drive", "v3", "drives"]) => http::json(
                200,
                &json!({"drives": [{"id": "mock-drive-1", "name": "Mock shared drive"}]}),
            ),
            ("GET", ["drive", "v3", "files", id]) if media => self.media(id)?,
            ("GET", ["drive", "v3", "files", id]) => http::json(200, &self.metadata(id)?),
            ("PATCH", ["drive", "v3", "files", id]) => {
                self.update(id, &json_body()?, query, None)?;
                http::json(200, &self.metadata(id)?)
            }
            ("DELETE", ["drive", "v3", "files", id]) => {
                self.files
                    .remove(*id)
                    .ok_or_else(|| DriveError::not_found(id))?;
                http::empty(204)
            }
            ("POST", ["drive", "v3", "files", id, "copy"]) => {
                let source = self.file(id)?;
                let mut body = json_body()?;
                if body.get("name").is_none() {
                    body["name"] = json!(format!("Copy of {}", source.name));
                }
                if body.get("mimeType").is_none() {
                    body["mimeType"] = json!(source.mime_type);
                }
                let content = source.content.clone();
                let copy = self.create(&body, content);
                http::json(200, &self.metadata(&copy)?)
            }
            ("GET", ["drive", "v3", "files", id, "export"]) => {
                let file = self.file(id)?;
                if !file.mime_type.starts_with(GOOGLE_TYPE_PREFIX) {
                    return Err(DriveError {
                        status: 403,
                        reason: "fileNotExportable",
                        message: "Export only supports Docs Editors files.".to_owned(),
                    });
                }
                let Some(mime_type) = param(query, "mimeType") else {
                    return Err(DriveError::bad_request("mimeType is required"));
                };
                http::body(200, mime_type, file.content.clone())
            }
            ("GET", ["drive", "v3", "files", id, "comments"]) => {
                self.file(id)?;
                http::json(200, &json!({"comments": []}))
            }
            ("GET", ["drive", "v3", "files", id, "permissions"]) => {
                self.file(id)?;
                http::json(
                    200,
                    &json!({"permissions": [{
                        "id": "mock-permission-1",
                        "type": "user",
                        "role": "owner",
                        "emailAddress": OWNER,
                        "displayName": "Mock Owner",
                        "deleted": false,
                    }]}),
                )
            }
            ("GET", ["drive", "v3", "files", id, "revisions", _]) if media => self.media(id)?,
            ("POST", ["upload", "drive", "v3", "files"]) => {
                let (metadata, content) = multipart(request)?;
                let id = self.create(&metadata, content);
                http::json(200, &self.metadata(&id)?)
            }
            ("PATCH", ["upload", "drive", "v3", "files", id]) => {
                let (metadata, content) = multipart(request)?;
                self.update(id, &metadata, query, Some(content))?;
                http::json(200, &self.metadata(id)?)
            }
            ("POST", ["v1", "documents", operation]) => {
                let Some(id) = operation.strip_suffix(":batchUpdate") else {
                    return Err(DriveError::not_found(operation));
                };
                http::json(200, &self.batch_update(id, &json_body()?)?)
            }
            _ => {
                return Err(DriveError {
                    status: 404,
                    reason: "notFound",
                    message: "Not Found".to_owned(),
                });
            }
        };
        Ok(response)
    }

    fn file(&self, id: &str) -> Result<&File, DriveError> {
        self.files.get(id).ok_or_else(|| DriveError::not_found(id))
    }

    fn metadata(&self, id: &str) -> Result<Value, DriveError> {
        let file = self.file(id)?;
        let google_type = file.mime_type.starts_with(GOOGLE_TYPE_PREFIX);
        let mut metadata = json!({
            "id": id,
            "name": file.name,
            "mimeType": file.mime_type,
            "createdTime": TIMESTAMP,
            "modifiedTime": TIMESTAMP,
            "starred": false,
            "trashed": file.trashed,
            "owners": [{"emailAddress": OWNER}],
            "parents": file.parents,
            "webViewLink": format!("{}/file/d/{id}/view", self.origin),
            "writersCanShare": true,
            "capabilities": {
                "canEdit": true,
                "canAddChildren": file.mime_type == FOLDER,
                "canMoveItemWithinDrive": true,
                "canTrash": true,
                "canUntrash": true,
            },
        });
        // Drive reports no size for its own types.
        if !google_type {
            metadata["size"] = json!(file.content.len().to_string());
        }
        Ok(metadata)
    }

    fn media(&self, id: &str) -> Result<Response, DriveError> {
        let file = self.file(id)?;
        if file.mime_type.starts_with(GOOGLE_TYPE_PREFIX) {
            return Err(DriveError {
                status: 403,
                reason: "fileNotDownloadable",
                message: "Only files with binary content can be downloaded. Use Export with Docs Editors files.".to_owned(),
            });
        }
        Ok(http::body(200, &file.mime_type, file.content.clone()))
    }

    /// `files.list`, with the parts of `q` Connect sends: `trashed`,
    /// `name contains`, `fullText contains`, `mimeType =`, and `in parents`.
    fn list(&self, query: &[(String, String)]) -> Value {
        let q = param(query, "q").unwrap_or_default();
        let trashed = if q.contains("trashed = true") {
            Some(true)
        } else if q.contains("trashed = false") {
            Some(false)
        } else {
            None
        };
        let name = quoted_after(q, "name contains ");
        let full_text = quoted_after(q, "fullText contains ");
        let mime_type = quoted_after(q, "mimeType = ");
        let parent = quoted_before(q, " in parents");
        let contains = |text: &str, part: &str| text.to_lowercase().contains(&part.to_lowercase());
        let matching: Vec<&String> = self
            .files
            .iter()
            .filter(|(_, file)| {
                trashed.is_none_or(|trashed| file.trashed == trashed)
                    && name.is_none_or(|name| contains(&file.name, name))
                    && full_text.is_none_or(|text| {
                        contains(&file.name, text)
                            || contains(&String::from_utf8_lossy(&file.content), text)
                    })
                    && mime_type.is_none_or(|mime_type| file.mime_type == mime_type)
                    && parent.is_none_or(|parent| file.parents.iter().any(|id| id == parent))
            })
            .map(|(id, _)| id)
            .collect();

        let page_size = param(query, "pageSize")
            .and_then(|size| size.parse::<usize>().ok())
            .unwrap_or(100)
            .max(1);
        let start = param(query, "pageToken")
            .and_then(|token| token.parse::<usize>().ok())
            .unwrap_or(0);
        let files: Vec<Value> = matching
            .iter()
            .skip(start)
            .take(page_size)
            .filter_map(|id| self.metadata(id).ok())
            .collect();
        let mut page = json!({"files": files, "incompleteSearch": false});
        if start + page_size < matching.len() {
            page["nextPageToken"] = json!((start + page_size).to_string());
        }
        page
    }

    fn create(&mut self, metadata: &Value, content: Vec<u8>) -> String {
        self.created += 1;
        let id = format!("mock-file-{}", self.created);
        let parents = string_array(&metadata["parents"]);
        self.files.insert(
            id.clone(),
            File {
                name: metadata["name"].as_str().unwrap_or("Untitled").to_owned(),
                mime_type: metadata["mimeType"]
                    .as_str()
                    .unwrap_or("application/octet-stream")
                    .to_owned(),
                parents: if parents.is_empty() {
                    vec!["root".to_owned()]
                } else {
                    parents
                },
                trashed: false,
                content,
            },
        );
        id
    }

    fn update(
        &mut self,
        id: &str,
        metadata: &Value,
        query: &[(String, String)],
        content: Option<Vec<u8>>,
    ) -> Result<(), DriveError> {
        let file = self
            .files
            .get_mut(id)
            .ok_or_else(|| DriveError::not_found(id))?;
        if let Some(name) = metadata["name"].as_str() {
            file.name = name.to_owned();
        }
        if let Some(mime_type) = metadata["mimeType"].as_str() {
            file.mime_type = mime_type.to_owned();
        }
        if let Some(trashed) = metadata["trashed"].as_bool() {
            file.trashed = trashed;
        }
        if let Some(removed) = param(query, "removeParents") {
            file.parents
                .retain(|parent| !removed.split(',').any(|removed| removed == parent));
        }
        if let Some(added) = param(query, "addParents") {
            file.parents.extend(added.split(',').map(str::to_owned));
        }
        if let Some(content) = content {
            file.content = content;
        }
        Ok(())
    }

    /// Docs' `documents.batchUpdate`: `replaceAllText` (case-sensitive) and
    /// `insertText` at the end, which is what Connect sends.
    fn batch_update(&mut self, id: &str, body: &Value) -> Result<Value, DriveError> {
        let file = self
            .files
            .get_mut(id)
            .filter(|file| file.mime_type == DOCUMENT)
            .ok_or_else(|| DriveError {
                status: 404,
                reason: "notFound",
                message: "Requested entity was not found.".to_owned(),
            })?;
        let mut text = String::from_utf8_lossy(&file.content).into_owned();
        let mut replies = Vec::new();
        for request in body["requests"].as_array().into_iter().flatten() {
            if let Some(find) = request["replaceAllText"]["containsText"]["text"].as_str() {
                let changed = text.matches(find).count();
                let replacement = request["replaceAllText"]["replaceText"]
                    .as_str()
                    .unwrap_or_default();
                text = text.replace(find, replacement);
                // Docs leaves the count out of a reply that matched nothing.
                replies.push(if changed == 0 {
                    json!({"replaceAllText": {}})
                } else {
                    json!({"replaceAllText": {"occurrencesChanged": changed}})
                });
            } else if let Some(inserted) = request["insertText"]["text"].as_str() {
                text.push_str(inserted);
                replies.push(json!({}));
            } else {
                return Err(DriveError::bad_request(
                    "Invalid requests: the mock knows replaceAllText and insertText",
                ));
            }
        }
        file.content = text.into_bytes();
        Ok(json!({"documentId": id, "replies": replies}))
    }
}

fn string_array(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect()
}

/// The single-quoted string after `term` in a Drive query.
fn quoted_after<'a>(q: &'a str, term: &str) -> Option<&'a str> {
    let (_, rest) = q.split_once(term)?;
    let (value, _) = rest.strip_prefix('\'')?.split_once('\'')?;
    Some(value)
}

/// The single-quoted string before `term` in a Drive query.
fn quoted_before<'a>(q: &'a str, term: &str) -> Option<&'a str> {
    let (rest, _) = q.split_once(term)?;
    let (_, value) = rest.strip_suffix('\'')?.rsplit_once('\'')?;
    Some(value)
}

/// The two parts of an `uploadType=multipart` body: the file's metadata and
/// its content.
fn multipart(request: &Incoming) -> Result<(Value, Vec<u8>), DriveError> {
    let malformed = || DriveError::bad_request("Malformed multipart body.");
    let boundary = request
        .header(header::CONTENT_TYPE)
        .filter(|content_type| content_type.starts_with("multipart/related"))
        .and_then(|content_type| content_type.split_once("boundary="))
        .map(|(_, boundary)| boundary.trim_matches('"'))
        .ok_or_else(malformed)?;
    let delimiter = format!("--{boundary}");
    let mut parts = split(&request.body, delimiter.as_bytes())
        .into_iter()
        .skip(1)
        .filter_map(|part| {
            // Headers, a blank line, the part's bytes, and the line break
            // that belongs to the next delimiter.
            let body = find(part, b"\r\n\r\n").map(|at| &part[at + 4..])?;
            Some(body.strip_suffix(b"\r\n").unwrap_or(body))
        });
    let metadata = parts
        .next()
        .and_then(|part| serde_json::from_slice(part).ok())
        .ok_or_else(malformed)?;
    let content = parts.next().ok_or_else(malformed)?;
    Ok((metadata, content.to_vec()))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn split<'a>(mut bytes: &'a [u8], delimiter: &[u8]) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    while let Some(at) = find(bytes, delimiter) {
        parts.push(&bytes[..at]);
        bytes = &bytes[at + delimiter.len()..];
    }
    parts.push(bytes);
    parts
}

#[cfg(test)]
mod test {
    use super::{quoted_after, quoted_before, split};

    #[test]
    fn query_terms_give_their_quoted_strings() {
        let q = "(name contains 'plan' and 'mock-folder-1' in parents) and trashed = false";
        assert_eq!(quoted_after(q, "name contains "), Some("plan"));
        assert_eq!(quoted_before(q, " in parents"), Some("mock-folder-1"));
        assert_eq!(quoted_after(q, "mimeType = "), None);
    }

    #[test]
    fn a_body_splits_at_each_delimiter() {
        assert_eq!(
            split(b"--b\r\none\r\n--b\r\ntwo\r\n--b--", b"--b"),
            [&b""[..], b"\r\none\r\n", b"\r\ntwo\r\n", b"--"]
        );
    }
}
