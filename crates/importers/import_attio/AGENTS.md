# import_attio

Role model for `pattern-importer`; keep it exemplary, change the skill when you change the shape.

Read-only Attio CRM inventory through Attio's REST v2 API on the user's `attio`
connection, for the reviewed importer in `crates/importers/import`, behind
`enable-attio-import`. Reads go through `connectors::ApiConnectionsService` and
the paced transport in `import_tracker`, like `crates/importers/import_hubspot`.
`src/standin.rs` (feature `standin`) is a synthetic workspace for tests: keep its
data synthetic and its "not Attio" label. Check: `cargo test -p import_attio_core -p import_attio_outbound`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Never accept request paths or bodies from callers: every URL and body comes
  from `AttioRead`. Inventory never writes to Attio.
- Records page by `created_at` with strict `$gt` queries, then read a boundary
  moment whole with `$eq`, so mid-read creates and deletes never shift a
  survivor out. Too many at one moment, or an answer ignoring the filter, fails.
- Errors keep no provider text: only the status and an allowlisted Attio
  `code`, so `AttioError`'s `Display`/`Debug` are safe to record. A transport
  error drops its cause, which can carry the proxy URL.
- A 403 is `MissingScope` only when the scopes from `GET /v2/self` lack one the
  read needs.
- A 404 on deal stages is checked against a fresh object list: deals gone is a
  warning, still listed fails with `DealStagesNotFound`.
- Fields the docs mark required stay required in wire shapes; never
  `#[serde(default)]` one. Values without timestamps or type are skipped with a
  warning. Fixtures come from Attio's OpenAPI document, not captures.
- A connection with no vendor credential (Macro Connect) is refused before any
  read (`UnverifiableConnection`). `read` re-resolves the connection afterwards
  (`ConnectionChanged`) and the import re-checks before staging; `inventory`
  skips it, for callers that stage nothing.
- Warnings and span fields carry ids, slugs and counts only.
