# static_file_service_client

## What it is

Shared infrastructure for attachments and uploads — the HTTP client for the
static file service (SFS): put, get, and delete a file by key over
internal-auth-key-authenticated requests.

## Start here

- `src/lib.rs`: `StaticFileServiceClient`, constructed with the internal auth
  key and base URL; sets `x-internal-auth-key` on every request.
- `src/put_file.rs`, `src/get_file.rs`, `src/delete_file.rs`: one request each.
- `src/read_range.rs`: `read_file_range`, part of a file through the
  distribution's `/file/{id}` with a `Range` header; a server that ignores the
  range is read only as far as the range's end.

## Scope

- Owns: the raw HTTP contract with the static file service.
- Not here: deciding what gets uploaded or how a static file reference is
  modeled for a feature → `crates/documents/static_file`, `crates/ai/attachment`.

## Boundaries

- Depends on: `sfs_types`, `macro_aws_config`, `macro_tower_layers` (trace
  headers), `nom` (`Content-Range`), `reqwest`.
- Used by: `services/document_storage_service`, `services/agent_harness_service`,
  `services/email_service`, `crates/comms/channels`, `crates/agents/cursor_cloud_agents`,
  `crates/ai/agent_tools`, `crates/ai/image_generation`, `crates/comms/messages` (feature
  `static_media`).

## Recipes

- Add a new SFS endpoint: new `src/<verb>_file.rs` → `pub mod` in `src/lib.rs`
  → method on `StaticFileServiceClient`.

## Checks

- `cargo test -p static_file_service_client` (`SQLX_OFFLINE` unset).

## Gotchas

- reqwest sends an empty body with no `Content-Length`, and S3 refuses a
  presigned PUT without one (411 Length Required). Set the header on every
  upload to a presigned URL, as `put_file.rs` does.
- A reqwest error prints its request URL, and an upload URL's query holds the
  presigned credentials and session token. `put_file.rs` strips every reqwest
  error with `without_url()` before it leaves the client; keep that on new
  requests.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`
