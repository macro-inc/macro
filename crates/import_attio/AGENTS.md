# import_attio

## What it is

Read-only Attio CRM inventory (workspace, members, deal stages, companies,
people, deals, custom attribute slugs), read through Attio's REST v2 API on the
user's `attio` connection. Used by the reviewed workspace importer in
`crates/import`, behind `enable-attio-import`.

## Start here

- `src/domain.rs`: the typed inventory, `AttioError`, `Scope` and the
  `AttioConnections` read port.
- `src/outbound/client.rs`: `AttioRead` (the closed set of requests), paging and
  error mapping.
- `src/outbound/client/wire.rs`: every answer shape, each citing its reference
  page; `src/outbound/client/fixtures/` is built from Attio's OpenAPI document,
  not captures.
- `src/standin.rs`: `AttioStandin` (feature `standin`), a stateful synthetic
  workspace that tests answer the connectors fake with.

## Boundaries

- Reads only, through `connectors::ApiConnectionsService` and the shared paced,
  retried transport in `import_tracker::outbound::connection`, like
  `crates/import_hubspot`.
- Planning, authorization, approval and writes belong to `crates/import`;
  credentials to `crates/connectors`.

## Checks

- `cargo test -p import_attio`

## Gotchas

- Never accept request paths or bodies from callers: every URL and body comes
  from `AttioRead`. Inventory never writes to Attio.
- Records page by `created_at` with strict `$gt` queries, then read a boundary
  moment whole with `$eq`, so records created or deleted mid-read never shift a
  survivor out. Too many at one moment, or an answer that ignores the filter,
  fails the read.
- Errors keep no provider text: only the status and an allowlisted Attio `code`,
  so `AttioError`'s `Display` and `Debug` are safe to record. A transport error
  drops its cause, which can carry the proxy URL.
- A 403 is `MissingScope` only when the token's scopes from `GET /v2/self` lack
  one the read needs; Attio's codes say nothing about scopes.
- A 404 on deal stages is checked against a fresh object list: deals gone means
  deals are off (a warning), still listed fails with `DealStagesNotFound`.
- A field the docs mark required stays required in the wire shapes; never
  `#[serde(default)]` one. Values without their timestamps or type are skipped
  with a warning.
- A connection with no vendor credential (Macro Connect) is refused before any
  read (`UnverifiableConnection`). `read` re-resolves the connection afterwards
  (`ConnectionChanged`), and the import runs that check again just before
  staging; `inventory` skips it, for callers that stage nothing.
- Warnings and span fields carry ids, slugs and counts only, never names,
  emails, domains or bodies.
- Keep the stand-in's data synthetic and its "not Attio" label.

## Related

- Rules: `.agents/rules/observability.md`
- Crates: `crates/import_hubspot`, `crates/import_tracker`, `crates/import`
