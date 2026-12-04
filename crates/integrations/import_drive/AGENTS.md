# import_drive

## What it is

Read-only Google Drive inventory (My Drive tree), Docs/Sheets/Slides exports
and file downloads, used by the reviewed workspace importer in
`crates/integrations/import`.

## Start here

- `core/src/lib.rs`: `Item`/`ItemKind`, `Inventory`, `ExportFormat`,
  `DriveError` and the `DriveConnections` read port.
- `outbound/src/client.rs`: `DriveApi` and `DriveRead` (the closed set of
  requests), paging and the tree walk; `client/wire.rs` holds Drive v3's JSON
  shapes and `client/fixtures/` scripted, real-shaped answers.

## Boundaries

Reads only, through the user's `google_drive` connection
(`connectors_core::service::ApiConnectionsService`, bytes via `call_bytes`) and the shared
paced, retried transport in `import_tracker_outbound::connection`. Planning,
authorization, approval and writes to Macro belong to `import`; credentials
belong to `connectors`.

## Checks

- `cargo test -p import_drive_core -p import_drive_outbound`

## Gotchas

- Never accept request paths from callers; every URL comes from `DriveRead`
  on `www.googleapis.com`. The importer never writes to Drive.
- One `files.list` over the user's corpus (`trashed=false`), then the tree is
  rebuilt from `parents`: only items reachable from My Drive's root are
  imported; the rest (shared with the user but not added, other people's
  folders) is only counted (`outside_my_drive`).
- Paging is complete or an error: a repeated `pageToken` fails the read; a
  value Google refuses (400 `invalid`) on a continuation, unless Google
  locates it elsewhere, or a page marked `incompleteSearch`, starts the
  listing over from page one, at most `LISTING_RESTARTS` times (then
  `ListingIncomplete`); the same 400 on the first page fails. Unreadable items are skipped with a warning that names
  nothing.
- Listed items carry `capabilities.canDownload` (`Item::can_download`, false
  when unsaid). `export` and `download` read the item's current state first
  (`DriveRead::Current`: `size,trashed,capabilities/canDownload`), and
  `download` its current size: `Trashed` (Drive still serves a trashed file
  by id, saying so), `Restricted`, `SizeUnknown` and `TooLarge` are refused
  before any bytes. An export's size is known only as it arrives; every body
  is read only up to the caller's limit (`call_bytes` with a limit; the
  importer passes Google's 10 MB export cap for exports and 50 MB for
  downloads), so neither a grown file nor a big export is held.
- The transport is `Connections::google`: errors are classified from
  Google's structured reasons (`error.errors[].reason`, `ErrorInfo.reason`,
  `location: pageToken`) and the rest of the envelope is dropped; holds
  without `Retry-After`, and after transport failures, are jittered.
  `userRateLimitExceeded`/`rateLimitExceeded` (403) and 429 are retried and
  stay `RateLimited` once retries run out; `dailyLimitExceeded` is
  `ProjectQuota` (Macro's daily project quota) without retrying; a 5xx is `Unavailable`;
  `insufficientPermissions` or `ACCESS_TOKEN_SCOPE_INSUFFICIENT` is
  `MissingScope` and a 401 `AccessLost` (both reconnect on the card); any
  other 403 `AccessDenied`; 404 `NotFound`. A refused value (400 `invalid`) is
  `InvalidValue`, located at the paging token or not.
- What is recorded: `DriveError` carries no provider text, file name or id
  (its `Decode` messages are static), so it is safe in rows, spans and logs;
  the reader's spans carry counts, bytes, pages and restarts; the Pipedream
  proxy spans carry the app and method, never the user id, and transport
  errors are stripped of their URL. The shared ledger lookup by source id
  (`get_own_by_foreign_id`) records the ledger row's id, never the Drive
  file id. The Pending create spans skip
  the creation principal. A binary copy's bytes go under the document's
  ordinary versioned key, so the shared storage upload finalizer handles it
  like any upload (it may make the copy Ready before the import publishes
  it; see `crates/integrations/import/AGENTS.md`), and its telemetry is the shared
  finalizer's.
