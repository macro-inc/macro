# import_drive

## What it is

Read-only Google Drive inventory (My Drive tree), Docs/Sheets/Slides exports
and file downloads, used by the reviewed workspace importer in `crates/import`.

## Start here

- `src/domain.rs`: `Item`/`ItemKind`, `Inventory`, `ExportFormat`,
  `DriveError` and the `DriveConnections` read port.
- `src/outbound/client.rs`: `DriveApi` and `DriveRead` (the closed set of
  requests), paging and the tree walk; `client/wire.rs` holds Drive v3's JSON
  shapes and `client/fixtures/` scripted, real-shaped answers.

## Boundaries

Reads only, through the user's `google_drive` connection
(`connectors::ApiConnectionsService`, bytes via `call_bytes`) and the shared
paced, retried transport in `import_tracker::outbound::connection`. Planning,
authorization, approval and writes to Macro belong to `import`; credentials
belong to `connectors`.

## Checks

- `cargo test -p import_drive`

## Gotchas

- Never accept request paths from callers; every URL comes from `DriveRead`
  on `www.googleapis.com`. The importer never writes to Drive.
- One `files.list` over the user's corpus (`trashed=false`), then the tree is
  rebuilt from `parents`: only items reachable from My Drive's root are
  imported; the rest (shared with the user but not added, other people's
  folders) is only counted (`outside_my_drive`).
- Paging is complete or an error: a repeated `pageToken` fails the read; a
  token Google rejects (400/404), or a page marked `incompleteSearch`, starts
  the listing over from page one, at most `LISTING_RESTARTS` times (then
  `Unavailable`). Unreadable items are skipped with a warning that names
  nothing.
- Listed items carry `capabilities.canDownload` (`Item::can_download`, false
  when unsaid). `export` and `download` read the item's current size and
  capability first (`DriveRead::Current`): `Restricted`, `SizeUnknown` and
  `TooLarge` are refused before any bytes, and the body itself is read only up
  to the limit (`call_bytes` with a limit), so a file that grew is never held.
- The transport is `Connections::google`: Google's text is never kept in an
  error, and holds without `Retry-After` are jittered. Drive answers rate
  limits with 403 as well as 429; the transport retries both and, once
  retries run out, a quota 403 or a 429 is `RateLimited` and a 5xx
  `Unavailable`. `insufficientPermissions` is `MissingScope`,
  `exportSizeLimitExceeded` is `ExportTooLarge`, any other 403 `AccessDenied`,
  404 `NotFound`, 401 `NotConnected`.
- `DriveError` carries no provider text, file name or id (its `Decode`
  messages are static), so it is safe in rows, spans and logs. Spans carry
  counts and bytes only.
