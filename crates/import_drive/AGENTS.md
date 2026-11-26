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
- Paging is complete or an error: a repeated `pageToken` fails the read.
  Unreadable items are skipped with a warning that names nothing.
- Drive answers rate limits with 403 as well as 429; the transport retries
  both. `insufficientPermissions` is `MissingScope`, `exportSizeLimitExceeded`
  is `ExportTooLarge`, 401 is `NotConnected`.
- `download` refuses a body over its limit; callers also skip files whose
  listed `size` is over it, so the proxy is never asked for them.
- Spans carry counts and bytes only, never file names or ids.
