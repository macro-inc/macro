//! API-connector mode: the Autodesk Platform Services reads Connect's
//! `autodesk` connector makes, over one synthetic hub, project, folder and
//! Fusion design, in the shapes of APS's Data Management v2 and OSS v2 docs.
//! A signed download URL points back at this mock, under [`SIGNED_PREFIX`],
//! and like S3's needs no token.
//! <https://aps.autodesk.com/en/docs/data/v2/reference/http/>

use axum::response::Response;
use serde_json::{Value, json};

use super::http;

/// Where the mock serves what a signed URL downloads, without a token.
pub(crate) const SIGNED_PREFIX: &str = "/mock-signed-s3/";

const HUB: &str = "a.mock-hub-1";
const PROJECT: &str = "a.mock-project-1";
const FOLDER: &str = "urn:adsk.wipprod:fs.folder:co.mock-folder-1";
const ITEM: &str = "urn:adsk.wipprod:dm.lineage:mock-item-1";
const VERSION: &str = "urn:adsk.wipprod:fs.file:vf.mock-item-1?version=1";
const BUCKET: &str = "wip.dm.prod";
const OBJECT: &str = "mock-design-1.f3d";
const CONTENT: &[u8] = b"Synthetic Fusion design.\n";
const TIMESTAMP: &str = "2026-01-01T00:00:00.000Z";

fn list(data: Value) -> Value {
    json!({"jsonapi": {"version": "1.0"}, "links": {"self": {"href": "mock"}}, "data": data})
}

fn item() -> Value {
    json!({
        "type": "items",
        "id": ITEM,
        "attributes": {
            "displayName": "Mock bracket",
            "lastModifiedTime": TIMESTAMP,
            "extension": {"type": "items:autodesk.fusion360:Design", "version": "1.0"},
        },
        "relationships": {"tip": {"data": {"type": "versions", "id": VERSION}}},
    })
}

fn version() -> Value {
    json!({
        "type": "versions",
        "id": VERSION,
        "attributes": {
            "name": "Mock bracket",
            "displayName": "Mock bracket",
            "versionNumber": 1,
            "storageSize": CONTENT.len(),
            "lastModifiedTime": TIMESTAMP,
            "extension": {"type": "versions:autodesk.fusion360:Design", "version": "1.0"},
        },
        "relationships": {"storage": {"data": {
            "type": "objects",
            "id": format!("urn:adsk.objects:os.object:{BUCKET}/{OBJECT}"),
        }}},
    })
}

/// A JSON:API error, as Data Management sends one.
fn not_found(detail: &str) -> Response {
    http::json(
        404,
        &json!({"jsonapi": {"version": "1.0"}, "errors": [
            {"status": "404", "code": "NOT_FOUND", "title": "Not Found", "detail": detail},
        ]}),
    )
}

/// The authenticated APS reads, by decoded path segments; `None` for a path
/// that isn't APS's.
pub(crate) fn respond(origin: &str, method: &str, segments: &[&str]) -> Option<Response> {
    let response = match (method, segments) {
        ("GET", ["project", "v1", "hubs"]) => http::json(
            200,
            &list(json!([{
                "type": "hubs",
                "id": HUB,
                "attributes": {
                    "name": "Mock hub",
                    "region": "US",
                    "extension": {"type": "hubs:autodesk.fusion360:Hub", "version": "1.0"},
                },
            }])),
        ),
        ("GET", ["project", "v1", "hubs", hub, "projects"]) if *hub == HUB => http::json(
            200,
            &list(json!([{
                "type": "projects",
                "id": PROJECT,
                "attributes": {"name": "Mock project"},
            }])),
        ),
        (
            "GET",
            [
                "project",
                "v1",
                "hubs",
                hub,
                "projects",
                project,
                "topFolders",
            ],
        ) if *hub == HUB && *project == PROJECT => http::json(
            200,
            &list(json!([{
                "type": "folders",
                "id": FOLDER,
                "attributes": {
                    "name": "Mock folder",
                    "displayName": "Mock folder",
                    "lastModifiedTime": TIMESTAMP,
                    "extension": {"type": "folders:autodesk.core:Folder", "version": "1.0"},
                },
            }])),
        ),
        (
            "GET",
            [
                "data",
                "v1",
                "projects",
                project,
                "folders",
                folder,
                "contents",
            ],
        ) if *project == PROJECT && *folder == FOLDER => {
            let mut body = list(json!([item()]));
            body["included"] = json!([version()]);
            http::json(200, &body)
        }
        ("GET", ["data", "v1", "projects", project, "items", id])
            if *project == PROJECT && *id == ITEM =>
        {
            http::json(
                200,
                &json!({"jsonapi": {"version": "1.0"}, "data": item(), "included": [version()]}),
            )
        }
        (
            "GET",
            [
                "oss",
                "v2",
                "buckets",
                bucket,
                "objects",
                object,
                "signeds3download",
            ],
        ) if *bucket == BUCKET && *object == OBJECT => http::json(
            200,
            &json!({
                "status": "complete",
                "url": format!("{origin}{SIGNED_PREFIX}{OBJECT}"),
                "size": CONTENT.len(),
            }),
        ),
        ("GET", ["project" | "data", ..]) => not_found("The resource was not found"),
        ("GET", ["oss", ..]) => http::json(404, &json!({"reason": "Object not found"})),
        _ => return None,
    };
    Some(response)
}

/// What a signed URL downloads: S3's answer, which takes no token.
pub(crate) fn signed(path: &str) -> Response {
    match path.strip_prefix(SIGNED_PREFIX) {
        Some(OBJECT) => http::body(200, "application/octet-stream", CONTENT.to_vec()),
        _ => http::empty(404),
    }
}
