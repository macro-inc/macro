//! The `autodesk` connector's tools, over Autodesk Platform Services: the
//! Data Management API's hubs, projects, folders and items, and OSS's signed
//! downloads, with the user's token. Every tool reads. What APS answers is
//! read here by pure functions (`hub`, `entry`, `item`, `storage_location`,
//! `signed`, `refusal`); `call` only sends.
//! <https://aps.autodesk.com/en/docs/data/v2/reference/http/>

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use super::ToolError;
use crate::outbound::autodesk::{ApsAnswer, ApsError, AutodeskApi};

/// The largest file `download_file` returns, as `google_drive`'s
/// `download_file_content`: past it, `get_download_url`.
const MAX_DOWNLOAD_BYTES: usize = 10 * 1024 * 1024;
/// How long a signed download URL lasts. OSS takes 1 to 60.
const SIGNED_MINUTES: u32 = 10;
/// Folder contents per page; APS's own cap.
const PAGE_LIMIT: u32 = 50;
/// `list_projects` follows `links.next` this many pages at most.
const MAX_PROJECT_PAGES: u32 = 20;
/// A version Fusion keeps as a design, whose stored file is an `.f3d`.
const FUSION_DESIGN: &str = "versions:autodesk.fusion360:Design";
/// What a storage URN starts with; the rest is `<bucketKey>/<objectKey>`.
const OBJECT_URN: &str = "urn:adsk.objects:os.object:";
const SERVICE: &str = "Autodesk";

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_hubs"
            | "list_projects"
            | "list_folder_contents"
            | "get_item"
            | "get_download_url"
            | "download_file"
    )
}

fn tool(name: &str, title: &str, description: &str, input: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": true,
        },
    })
}

fn string(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn item_input() -> Value {
    json!({"type": "object", "required": ["project_id", "item_id"], "properties": {
        "project_id": string("Project ID from list_projects, for example b.1a2b3c."),
        "item_id": string("Item ID from list_folder_contents, for example urn:adsk.wipprod:dm.lineage:AbC."),
    }})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "list_hubs",
            "List hubs",
            "List the Autodesk hubs the user can reach: Fusion teams, personal hubs, and Autodesk Construction Cloud or BIM 360 accounts, with each hub's type and region.",
            json!({"type": "object", "properties": {}}),
        ),
        tool(
            "list_projects",
            "List projects",
            "List a hub's projects.",
            json!({"type": "object", "required": ["hub_id"], "properties": {
                "hub_id": string("Hub ID from list_hubs, for example a.1a2b3c."),
            }}),
        ),
        tool(
            "list_folder_contents",
            "List folder contents",
            "List a project's top folders, or with folder_id one folder's folders and items, 50 a page. Items carry their latest version. When next_page is in the result, call again with page set to it.",
            json!({"type": "object", "required": ["hub_id", "project_id"], "properties": {
                "hub_id": string("Hub ID from list_hubs."),
                "project_id": string("Project ID from list_projects."),
                "folder_id": string("Folder ID from an earlier call. Omit for the project's top folders."),
                "page": {"type": "integer", "minimum": 0, "description": "Page of a folder's contents, from next_page (default 0)."},
            }}),
        ),
        tool(
            "get_item",
            "Get item",
            "Get a file's latest version: its name, version, file type, size, and storage.",
            item_input(),
        ),
        tool(
            "get_download_url",
            "Get download URL",
            &format!(
                "Get a signed URL that downloads a file's latest version for {SIGNED_MINUTES} minutes, without credentials. A file stored in parts gives urls, in order. Versions with no file of their own (Fusion drawings) have none."
            ),
            item_input(),
        ),
        tool(
            "download_file",
            "Download file",
            "Download a file's latest version as base64, up to 10 MB; get_download_url takes larger files.",
            item_input(),
        ),
    ]
}

#[derive(Default, Deserialize)]
struct Args {
    hub_id: Option<String>,
    project_id: Option<String>,
    folder_id: Option<String>,
    item_id: Option<String>,
    page: Option<u32>,
}

fn arguments(value: &Value) -> Result<Args, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn required<'a>(key: &str, value: Option<&'a String>) -> Result<&'a str, ToolError> {
    match value.map(|value| value.trim()) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(ToolError::Failed(format!("{key} is required"))),
    }
}

fn failed(message: &str) -> ToolError {
    ToolError::Failed(message.to_owned())
}

/// What APS said went wrong, in its own words: Data Management's JSON:API
/// `errors`, the authentication service's `developerMessage`, or OSS's
/// `reason`. At most 200 characters.
fn detail(body: &[u8]) -> String {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let error = &value["errors"][0];
    let text = [
        &error["detail"],
        &error["title"],
        &value["developerMessage"],
        &value["reason"],
        &value["message"],
    ]
    .into_iter()
    .find_map(|text| text.as_str().filter(|text| !text.trim().is_empty()))
    .unwrap_or("no message");
    text.chars().take(200).collect()
}

/// A call APS didn't answer with success. A 401 is a stale token: the
/// gateway refreshes and calls again.
fn refusal(error: &ApsError) -> ToolError {
    let answer = match error {
        ApsError::Unreachable { .. } => {
            return failed("Couldn't reach Autodesk; try again");
        }
        ApsError::Refused(answer) => answer,
    };
    let detail = detail(&answer.body);
    let text = match answer.status {
        401 => return ToolError::Unauthorized,
        403 => format!("Autodesk refused access (403): {detail}"),
        404 => format!("Autodesk found nothing there (404): {detail}"),
        429 => match answer.retry_after.as_deref().map(str::trim) {
            Some(seconds) if !seconds.is_empty() => {
                format!("Rate limited by Autodesk (429); try again in {seconds} seconds")
            }
            _ => "Rate limited by Autodesk (429); try again later".to_owned(),
        },
        status @ 500.. => format!("Autodesk failed ({status}); try again"),
        status => format!("{SERVICE} returned {status}: {detail}"),
    };
    ToolError::Failed(text)
}

fn json_of(answer: &ApsAnswer) -> Result<Value, ToolError> {
    serde_json::from_slice(&answer.body)
        .map_err(|_| failed("Autodesk answered with something that isn't JSON"))
}

/// The `data` array of a JSON:API list.
fn data_array(body: &Value) -> Result<&Vec<Value>, ToolError> {
    body["data"]
        .as_array()
        .ok_or_else(|| failed("Autodesk's answer has no data list"))
}

fn hub(raw: &Value) -> Value {
    let attributes = &raw["attributes"];
    json!({
        "id": raw["id"],
        "name": attributes["name"],
        "type": attributes["extension"]["type"],
        "region": attributes["region"],
    })
}

fn project(raw: &Value) -> Value {
    json!({"id": raw["id"], "name": raw["attributes"]["name"]})
}

/// The page `links.next` points at, when there is one: its `page[number]`,
/// else the one after `current`.
fn next_page(body: &Value, current: u32) -> Option<u32> {
    let next = &body["links"]["next"];
    let href = next["href"].as_str().or_else(|| next.as_str());
    if next.is_null() || href.is_some_and(|href| href.trim().is_empty()) {
        return None;
    }
    let numbered = href.and_then(|href| Url::parse(href).ok()).and_then(|url| {
        url.query_pairs()
            .find(|(key, _)| key == "page[number]")
            .and_then(|(_, value)| value.parse::<u32>().ok())
    });
    // A next page that names this one again would loop forever.
    Some(
        numbered
            .filter(|page| *page > current)
            .unwrap_or(current + 1),
    )
}

/// The version a JSON:API resource's `relationships.tip` names, from the
/// answer's `included` list.
fn tip<'a>(resource: &Value, included: &'a Value) -> Option<&'a Value> {
    let id = resource["relationships"]["tip"]["data"]["id"].as_str()?;
    included
        .as_array()?
        .iter()
        .find(|version| version["id"].as_str() == Some(id))
}

/// One folder or item of a folder's contents, with an item's latest version
/// when the answer includes it.
fn entry(raw: &Value, included: &Value) -> Value {
    let attributes = &raw["attributes"];
    let kind = match raw["type"].as_str() {
        Some("folders") => "folder",
        Some("items") => "item",
        _ => "other",
    };
    let name = attributes["displayName"]
        .as_str()
        .or_else(|| attributes["name"].as_str());
    let mut entry = json!({
        "kind": kind,
        "id": raw["id"],
        "name": name,
        "item_type": attributes["extension"]["type"],
        "last_modified": attributes["lastModifiedTime"],
    });
    if kind == "item"
        && let Some(version) = tip(raw, included)
    {
        entry["version_id"] = version["id"].clone();
        entry["version_number"] = version["attributes"]["versionNumber"].clone();
    }
    entry
}

/// The extension of a file or object name, lowercased; `None` without one.
fn extension(name: &str) -> Option<String> {
    let last = name.rsplit('/').next()?;
    let (stem, extension) = last.rsplit_once('.')?;
    (!stem.is_empty() && !extension.is_empty() && extension.len() <= 16)
        .then(|| extension.to_ascii_lowercase())
}

/// A version's file type: its own `fileType`, else the stored object's
/// extension, else `f3d` for a Fusion design, else the name's extension.
fn file_type(version: &Value, object_key: Option<&str>, name: &str) -> Option<String> {
    let attributes = &version["attributes"];
    attributes["fileType"]
        .as_str()
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .map(str::to_ascii_lowercase)
        .or_else(|| object_key.and_then(extension))
        .or_else(|| {
            (attributes["extension"]["type"].as_str() == Some(FUSION_DESIGN))
                .then(|| "f3d".to_owned())
        })
        .or_else(|| extension(name))
}

/// Where OSS keeps a stored object: `urn:adsk.objects:os.object:<bucket>/<key>`.
/// The bucket has no `/`; the key may.
fn storage_location(urn: &str) -> Result<(&str, &str), ToolError> {
    urn.strip_prefix(OBJECT_URN)
        .and_then(|rest| rest.split_once('/'))
        .filter(|(bucket, key)| !bucket.is_empty() && !key.is_empty())
        .ok_or_else(|| failed("Autodesk gave a storage location Connect can't read"))
}

/// An item's latest version, as the tools return it.
#[derive(Debug, PartialEq)]
struct Item {
    id: String,
    name: String,
    version_id: String,
    version_number: Option<u64>,
    file_type: Option<String>,
    size: Option<u64>,
    storage_urn: Option<String>,
}

impl Item {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "version_id": self.version_id,
            "version_number": self.version_number,
            "file_type": self.file_type,
            "size": self.size,
            "storage_urn": self.storage_urn,
        })
    }
}

/// An item from `GET /data/v1/projects/{project}/items/{item}`, whose tip
/// version comes in `included`.
fn item(body: &Value) -> Result<Item, ToolError> {
    let data = &body["data"];
    let id = data["id"]
        .as_str()
        .ok_or_else(|| failed("Autodesk's answer has no item"))?;
    let version = tip(data, &body["included"])
        .ok_or_else(|| failed("Autodesk gave no latest version for this item"))?;
    let attributes = &version["attributes"];
    let name = [
        &data["attributes"]["displayName"],
        &attributes["displayName"],
        &attributes["name"],
    ]
    .into_iter()
    .find_map(Value::as_str)
    .unwrap_or_default()
    .to_owned();
    let storage_urn = version["relationships"]["storage"]["data"]["id"]
        .as_str()
        .map(str::to_owned);
    let object_key = storage_urn
        .as_deref()
        .and_then(|urn| storage_location(urn).ok())
        .map(|(_, key)| key);
    Ok(Item {
        id: id.to_owned(),
        file_type: file_type(version, object_key, &name),
        name,
        version_id: version["id"].as_str().unwrap_or_default().to_owned(),
        version_number: attributes["versionNumber"].as_u64(),
        size: attributes["storageSize"].as_u64(),
        storage_urn,
    })
}

/// Where OSS says to download an object from.
#[derive(Debug, PartialEq)]
enum Signed {
    One(String),
    /// A chunked object's parts, in byte order.
    Parts(Vec<(String, String)>),
}

/// `signeds3download`'s answer: one `url`, or for a chunked object a `urls`
/// map keyed by byte range (`0-5242879`), put in order of each range's start.
fn signed(body: &Value) -> Result<(Signed, Option<u64>), ToolError> {
    let size = body["size"].as_u64();
    if let Some(urls) = body["urls"].as_object().filter(|urls| !urls.is_empty()) {
        let mut parts: Vec<(String, String)> = urls
            .iter()
            .filter_map(|(range, url)| Some((range.clone(), url.as_str()?.to_owned())))
            .collect();
        if parts.len() != urls.len() {
            return Err(failed("Autodesk gave a download part with no URL"));
        }
        let start = |range: &str| {
            range
                .split('-')
                .next()
                .and_then(|start| start.trim().parse::<u64>().ok())
                .unwrap_or(u64::MAX)
        };
        parts.sort_by_key(|(range, _)| start(range));
        return Ok((Signed::Parts(parts), size));
    }
    match body["url"].as_str().filter(|url| !url.is_empty()) {
        Some(url) => Ok((Signed::One(url.to_owned()), size)),
        None => Err(failed("Autodesk gave no download URL for this file")),
    }
}

/// A signed URL Connect fetches itself: HTTPS, or the APS host it was given
/// (the vendor mock, on loopback).
fn fetchable(url: &str, base: &Url) -> Result<Url, ToolError> {
    Url::parse(url)
        .ok()
        .filter(|url| url.scheme() == "https" || url.origin() == base.origin())
        .ok_or_else(|| failed("Autodesk gave a download URL Connect won't fetch"))
}

async fn get_json(
    api: &AutodeskApi,
    token: &str,
    segments: &[&str],
    query: &[(&str, &str)],
) -> Result<Value, ToolError> {
    let answer = api
        .get(token, segments, query)
        .await
        .map_err(|error| refusal(&error))?;
    json_of(&answer)
}

async fn list_projects(api: &AutodeskApi, token: &str, hub_id: &str) -> Result<Value, ToolError> {
    let mut projects = Vec::new();
    let mut page = 0;
    loop {
        let number = page.to_string();
        let body = get_json(
            api,
            token,
            &["project", "v1", "hubs", hub_id, "projects"],
            &[("page[number]", &number)],
        )
        .await?;
        projects.extend(data_array(&body)?.iter().map(project));
        match next_page(&body, page) {
            Some(next) if next < MAX_PROJECT_PAGES => page = next,
            Some(_) => return Ok(json!({"projects": projects, "truncated": true})),
            None => return Ok(json!({"projects": projects})),
        }
    }
}

async fn list_folder_contents(
    api: &AutodeskApi,
    token: &str,
    args: &Args,
) -> Result<Value, ToolError> {
    let hub_id = required("hub_id", args.hub_id.as_ref())?;
    let project_id = required("project_id", args.project_id.as_ref())?;
    let folder_id = args
        .folder_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let Some(folder_id) = folder_id else {
        let body = get_json(
            api,
            token,
            &[
                "project",
                "v1",
                "hubs",
                hub_id,
                "projects",
                project_id,
                "topFolders",
            ],
            &[],
        )
        .await?;
        let included = &body["included"];
        let entries: Vec<Value> = data_array(&body)?
            .iter()
            .map(|raw| entry(raw, included))
            .collect();
        return Ok(json!({"entries": entries}));
    };
    let page = args.page.unwrap_or(0);
    let (number, limit) = (page.to_string(), PAGE_LIMIT.to_string());
    let body = get_json(
        api,
        token,
        &[
            "data", "v1", "projects", project_id, "folders", folder_id, "contents",
        ],
        &[("page[number]", &number), ("page[limit]", &limit)],
    )
    .await?;
    let included = &body["included"];
    let entries: Vec<Value> = data_array(&body)?
        .iter()
        .map(|raw| entry(raw, included))
        .collect();
    let mut result = json!({"entries": entries});
    if let Some(next) = next_page(&body, page) {
        result["next_page"] = json!(next);
    }
    Ok(result)
}

async fn get_item(api: &AutodeskApi, token: &str, args: &Args) -> Result<Item, ToolError> {
    let project_id = required("project_id", args.project_id.as_ref())?;
    let item_id = required("item_id", args.item_id.as_ref())?;
    let body = get_json(
        api,
        token,
        &["data", "v1", "projects", project_id, "items", item_id],
        &[],
    )
    .await?;
    item(&body)
}

/// The item and where to download its latest version from.
async fn signed_download(
    api: &AutodeskApi,
    token: &str,
    args: &Args,
) -> Result<(Item, Signed, Option<u64>), ToolError> {
    let item = get_item(api, token, args).await?;
    let urn = item.storage_urn.as_deref().ok_or_else(|| {
        failed("This version has no downloadable file (Fusion drawings, for one, have none)")
    })?;
    let (bucket, key) = storage_location(urn)?;
    let minutes = SIGNED_MINUTES.to_string();
    let body = get_json(
        api,
        token,
        &[
            "oss",
            "v2",
            "buckets",
            bucket,
            "objects",
            key,
            "signeds3download",
        ],
        &[("minutesExpiration", &minutes)],
    )
    .await?;
    let (signed, size) = signed(&body)?;
    let size = size.or(item.size);
    Ok((item, signed, size))
}

async fn get_download_url(api: &AutodeskApi, token: &str, args: &Args) -> Result<Value, ToolError> {
    let (item, signed, size) = signed_download(api, token, args).await?;
    let mut result = json!({
        "name": item.name,
        "file_type": item.file_type,
        "size": size,
        "expires_in_minutes": SIGNED_MINUTES,
    });
    match signed {
        Signed::One(url) => result["url"] = json!(url),
        Signed::Parts(parts) => {
            result["urls"] = parts
                .into_iter()
                .map(|(range, url)| json!({"range": range, "url": url}))
                .collect();
        }
    }
    Ok(result)
}

async fn download_file(api: &AutodeskApi, token: &str, args: &Args) -> Result<Value, ToolError> {
    let too_large =
        || failed("The file is over this tool's 10 MB limit; get_download_url gives a link to it");
    let (item, signed, size) = signed_download(api, token, args).await?;
    if size.is_some_and(|size| size > MAX_DOWNLOAD_BYTES as u64) {
        return Err(too_large());
    }
    let Signed::One(url) = signed else {
        return Err(too_large());
    };
    let url = fetchable(&url, api.base_url())?;
    let download =
        api.fetch_signed(url, MAX_DOWNLOAD_BYTES)
            .await
            .map_err(|error| match error {
                // The signature, not the user's token: no refresh helps.
                ApsError::Refused(ApsAnswer { status: 401, .. }) => {
                    failed("Autodesk refused the signed download URL (401)")
                }
                error => refusal(&error),
            })?;
    if download.truncated {
        return Err(too_large());
    }
    Ok(json!({
        "name": item.name,
        "file_type": item.file_type,
        "content": STANDARD.encode(&download.bytes),
    }))
}

pub async fn call(
    api: &AutodeskApi,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    let args = arguments(arguments_value)?;
    match name {
        "list_hubs" => {
            let body = get_json(api, token, &["project", "v1", "hubs"], &[]).await?;
            let hubs: Vec<Value> = data_array(&body)?.iter().map(hub).collect();
            Ok(json!({"hubs": hubs}))
        }
        "list_projects" => {
            let hub_id = required("hub_id", args.hub_id.as_ref())?;
            list_projects(api, token, hub_id).await
        }
        "list_folder_contents" => list_folder_contents(api, token, &args).await,
        "get_item" => Ok(get_item(api, token, &args).await?.json()),
        "get_download_url" => get_download_url(api, token, &args).await,
        "download_file" => download_file(api, token, &args).await,
        _ => Err(failed("Unknown tool")),
    }
}

#[cfg(test)]
mod test;
