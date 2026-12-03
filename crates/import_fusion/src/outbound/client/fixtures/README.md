# APS answer fixtures

These answers are **built from the shapes Autodesk documents** on the APS
Data Management v2 and OSS reference pages. They are **not recordings** of a
real Autodesk account: every id, name, URN, bucket, object key and signed URL
is synthetic. Keep them that way; never paste a real answer here.

| File | Endpoint | Reference page |
| --- | --- | --- |
| `hubs.json` | `GET /project/v1/hubs` | [hubs-GET](https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-GET/) |
| `projects_page_1.json`, `projects_page_2.json` | `GET /project/v1/hubs/:hub_id/projects`, two pages joined by a relative `links.next` | [hubs-hub_id-projects-GET](https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-hub_id-projects-GET/) |
| `top_folders.json`, `top_folders_empty.json`, `top_folders_project_root.json` (a Fusion Team project, whose one top folder is its root, named like the project) | `GET /project/v1/hubs/:hub_id/projects/:project_id/topFolders` | [hubs-hub_id-projects-project_id-topFolders-GET](https://aps.autodesk.com/en/docs/data/v2/reference/http/hubs-hub_id-projects-project_id-topFolders-GET/) |
| `contents_*.json` | `GET /data/v1/projects/:project_id/folders/:folder_id/contents`, items with their tip versions in `included` | [projects-project_id-folders-folder_id-contents-GET](https://aps.autodesk.com/en/docs/data/v2/reference/http/projects-project_id-folders-folder_id-contents-GET/) |
| `signeds3download_complete.json`, `signeds3download_chunked.json` | `GET /oss/v2/buckets/:bucketKey/objects/:objectKey/signeds3download` | [signeds3download-GET](https://aps.autodesk.com/en/docs/data/v2/reference/http/buckets-:bucketKey-objects-:objectKey-signeds3download-GET/) |
| `error.json` | any refusal (JSON:API `errors`) | the same pages' error responses |

The contents pages cover every case the client decides: a tip version picked
from `included` among older ones, each `fileType` fallback (the stored
object's extension, `f3d` for a Fusion design, the name's extension, none),
hidden items and folders, a tip missing from `included`, a storage id that is
not an OSS object, and nested folders.

Seen on a real Fusion Team hub (2026-12-03), not recorded: a project's
`topFolders` lists one folder, whose id is the project's `rootFolder` and
whose `displayName` is the project's name.

What a recording would still have to confirm: whether a Fusion design's
version carries `fileType` and `storageSize`, and what its storage object
key looks like.
