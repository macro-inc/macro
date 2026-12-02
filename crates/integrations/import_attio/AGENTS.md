# import_attio

## What it is

Read-only Attio CRM inventory (workspace, members, deal stages, companies,
people, deals, custom attribute slugs), read through Attio's REST v2 API on
the user's `attio` connection (Pipedream's Attio app). Used by the reviewed
workspace importer in `crates/integrations/import`.

## Start here

- `core/src/lib.rs`: the typed inventory, `AttioError`, `Scope` and the
  `AttioConnections` read port.
- `outbound/src/client.rs`: `AttioRead` (the closed set of requests),
  paging and the error mapping.
- `outbound/src/client/wire.rs`: every Attio answer shape and its decoding,
  each citing its reference page; `client/fixtures/` holds answers built from
  Attio's OpenAPI document (<https://api.attio.com/openapi/api>), not
  captures.

## Boundaries

Reads only, through `connectors::ApiConnectionsService` and the shared paced,
retried transport in `import_tracker::outbound::connection`, like
`import_hubspot`. Planning, authorization, approval and writes to Macro
belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_attio -p import_attio_core -p import_attio_outbound --all-features`

## Gotchas

- Never accept request paths or bodies from callers; every URL and body comes
  from `AttioRead` on `api.attio.com`. Inventory never writes to Attio.
- Reads and their docs: `GET /v2/self` (identify; `active: false` is
  `NeedsReauth`), `GET /v2/objects`, `GET /v2/workspace_members`,
  `GET /v2/objects/{object}/attributes?show_archived=true` (archived ones
  are listed so an archive mid-read cannot shift the offset pages, then
  skipped),
  `GET /v2/objects/deals/attributes/stage/statuses?show_archived=true`,
  `POST /v2/objects/{object}/records/query` with `{limit, offset, sorts,
  filter}`.
- Records page by `created_at` with no offsets
  (<https://docs.attio.com/rest-api/guides/filtering-and-sorting>,
  <https://docs.attio.com/rest-api/attribute-types/attribute-types-timestamp>):
  each query sorts by `created_at` ascending and asks for records created
  strictly after (`$gt`) the newest moment already resolved. A full page ends
  at a moment that may hold more records, so that moment is then read whole
  with one `$eq` query (`MOMENT_LIMIT`, 2000) before the read moves past it;
  a moment holding that many fails the read (`TooManyAtOneMoment`), and an
  answer that ignores the filter fails it too. A record created or deleted
  mid-read therefore never shifts a surviving one out. A page shorter than
  the limit ends it (500, the documented default; no larger maximum is
  documented). Still not a snapshot: values edited mid-read are read as they
  are when their query runs. Attribute lists page by `limit`/`offset`.
- Rate limits (<https://docs.attio.com/rest-api/guides/rate-limiting>): 100
  reads a second, plus a score-based limit on records queries. A 429 always
  carries `Retry-After` as an HTTP date, which `connectors::ApiResponse::
  retry_after` reads; the shared transport retries a bounded number of times.
- Errors keep no provider text (`AttioError`'s `Display` and `Debug` are safe
  to record): only the status and, for a 403, an allowlisted Attio error
  `code` (`AttioCode`); the shared transport keeps no other answer's body. 401 is `NeedsReauth`. Attio's 403 codes (`unauthorized`,
  `billing_error`) say nothing about scopes, so a 403 is `MissingScope` only
  when the token's scopes from `GET /v2/self` lack one the read needs (records
  need `record_permission:read` and `object_configuration:read`), else
  `Forbidden`. A 429 that outlasts the retries is `RateLimited`, a server
  error that does is an `Outage`; the last 429's `Retry-After` hold is kept for
  the next read. A transport failure is `Transport` with its cause dropped (it
  can carry the proxy URL). A 404 on the deal stages is read again
  against a fresh `GET /v2/objects`: deals gone from it means deals are off (a
  warning; companies and people still import), deals still listed fails the
  read with `DealStagesNotFound`, since a missing attribute or a proxy also
  answers 404.
- A field the docs mark required is required in `wire.rs` (`values`,
  `created_at`, member `email_address`, status flags, object `api_slug`, which
  is required but nullable); never `#[serde(default)]` one. Every value must
  carry a timestamp `active_from`, an `active_until` (`null` while active; a
  timestamp marks history, which is skipped) and the `attribute_type` of the
  attribute read; a value missing one is skipped with a warning naming the
  record id and slug. A record whose `workspace_id` or `object_id` is not the
  workspace's object fails the read.
- Deals are off by default in Attio: no `deals` in `GET /v2/objects` warns
  and still imports companies and people, with no deals requests.
- A connection whose source names no vendor credential (Macro Connect) is
  refused before anything is read, by `connected` and `read`
  (`UnverifiableConnection`): an account switch through it could never be
  noticed. After the last read the client resolves the user's `attio`
  connection again and hands the inventory on only if it is still enabled
  (`NotConnected`) and on the same vendor account
  (`ApiHandle::uses_same_credential`, else `ConnectionChanged`). `read` also
  returns that check (`Read::connection`), which the import runs once more as
  the last step before staging, after every ledger lookup, so a plan is
  never staged from an account the user replaced mid-read. `inventory` is
  `read` without the check, for callers that stage nothing.
- Warnings and span fields carry ids, slugs and counts only, never names,
  emails, domains or bodies.
- `standin::AttioStandin` (feature `standin`) is a stateful model of a
  synthetic workspace: `respond(method, url, body)` answers each request in
  the documented shapes, honouring a records query's `limit`, `offset`,
  `created_at` sort and filter, and records can be inserted or deleted between
  requests. Tests answer the connectors fake with it through
  `FakeConnection::answering_with`. It is labelled "Attio REST stand-in
  (synthetic records, Attio's documented shapes) — not Attio"; keep its data
  synthetic.
- The importer is off behind `enable-attio-import` in `crates/integrations/import` and
  the web.

## Related

- Rules: `.agents/rules/observability.md` · Crates: `crates/integrations/import_hubspot`,
  `crates/integrations/import_tracker`
