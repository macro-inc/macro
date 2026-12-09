# import_drive

Read-only Google Drive inventory (My Drive tree), Docs/Sheets/Slides exports and
file downloads for the reviewed workspace importer in `crates/importers/import`, through
the user's `google_drive` connection (on the `connect-v2` flag, the
connector's `google` provider, which lists `drive`; see
`crates/integrations/connectors/AGENTS.md`) and the shared paced, retried transport in
`import_tracker_outbound::connection`. Planning, authorization and writes
belong to `import`; credentials to `connectors`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p import_drive_core -p import_drive_outbound` (`client/fixtures/` hold real-shaped answers).

## Gotchas

- Never accept request paths from callers; every URL comes from `DriveRead` on
  `www.googleapis.com`. The importer never writes to Drive.
- One `files.list` over the user's corpus (`trashed=false`), then the tree is
  rebuilt from `parents`: only items reachable from My Drive's root are
  imported; the rest is only counted (`outside_my_drive`).
- Paging is complete or an error: a repeated `pageToken` fails the read. A
  refused continuation token (400 `invalid`) or an `incompleteSearch` page
  restarts the listing, at most `LISTING_RESTARTS` times
  (`ListingIncomplete`); the same 400 on the first page fails.
- `export` and `download` read the item's current state first
  (`DriveRead::Current`): `Trashed` (Drive still serves trashed files by id),
  `Restricted`, `SizeUnknown` and `TooLarge` are refused before any bytes.
  Every body is read only up to the caller's limit (10 MB exports, 50 MB
  downloads), so neither a grown file nor a big export is held.
- Errors are classified from Google's structured reasons, never its text:
  403 rate limits and 429 retry and end `RateLimited`; `dailyLimitExceeded` is
  `ProjectQuota` without retry; missing scope is `MissingScope` and 401
  `AccessLost` (both reconnect on the card); other 403 `AccessDenied`.
- `DriveError` carries no provider text, file name or id, so it is safe in
  rows, spans and logs. Spans carry counts, bytes, pages and restarts, never
  the user id or a Drive file id (the ledger lookup records the ledger row's
  id). Unreadable items are skipped with a warning that names nothing.
- A binary copy's bytes go under the document's ordinary versioned key, so the
  shared upload finalizer handles it (and may make it Ready before the import
  publishes it; see `crates/importers/import/AGENTS.md`).
