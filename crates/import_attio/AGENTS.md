# import_attio

## What it is

Read-only Attio CRM inventory (workspace, members, deal stages, companies,
people, deals, custom attribute slugs), read through Attio's REST v2 API on
the user's `attio` connection (Pipedream's Attio app). Used by the reviewed
workspace importer in `crates/import`.

## Start here

- `src/domain.rs`: the typed inventory, `AttioError`, `Scope` and the
  `AttioConnections` read port.
- `src/outbound/client.rs`: `AttioRead` (the closed set of requests),
  paging and the error mapping.
- `src/outbound/client/wire.rs`: every Attio answer shape and its decoding,
  each citing its reference page; `client/fixtures/` holds answers built from
  Attio's OpenAPI document (<https://api.attio.com/openapi/api>), not
  captures.

## Boundaries

Reads only, through `connectors::ApiConnectionsService` and the shared paced,
retried transport in `import_tracker::outbound::connection`, like
`import_hubspot`. Planning, authorization, approval and writes to Macro
belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_attio`

## Gotchas

- Never accept request paths or bodies from callers; every URL and body comes
  from `AttioRead` on `api.attio.com`. Inventory never writes to Attio.
- Reads and their docs: `GET /v2/self` (identify; `active: false` is
  `NeedsReauth`), `GET /v2/objects`, `GET /v2/workspace_members`,
  `GET /v2/objects/{object}/attributes`,
  `GET /v2/objects/deals/attributes/stage/statuses?show_archived=true`,
  `POST /v2/objects/{object}/records/query` with `{limit, offset, sorts,
  filter}`.
- Records page by `created_at`, not by a bare offset
  (<https://docs.attio.com/rest-api/guides/filtering-and-sorting>,
  <https://docs.attio.com/rest-api/guides/pagination>): each query sorts by
  `created_at` ascending and filters `created_at >= ` the newest record read,
  skipping ids already read, so a record deleted or created mid-read never
  shifts a surviving one out. Records created at one moment that fill a whole
  page fall back to offsets within that moment; a page there that brings
  nothing new fails the read. A page shorter than the limit ends it; 500 is
  the documented default, with no larger maximum documented. What is still
  not a snapshot: a record created after the read passed its moment is read
  only if created later than the newest read (new records are, as Attio stamps
  them now); a deletion inside a moment being paged by offset can skip a
  record of that moment; values edited mid-read are read as they are when
  their page is fetched. Attio documents no `record_id` sort, so there is no
  tiebreak inside one moment beyond Attio's own order. Attribute lists page
  by `limit`/`offset`.
- Rate limits (<https://docs.attio.com/rest-api/guides/rate-limiting>): 100
  reads a second, plus a score-based limit on records queries. A 429 always
  carries `Retry-After` as an HTTP date, which `connectors::ApiResponse::
  retry_after` reads; the shared transport retries a bounded number of times.
- Errors keep no provider text (`AttioError`'s `Display` and `Debug` are safe
  to record): only the status and an allowlisted Attio error `code`
  (`AttioCode`). 401 is `NeedsReauth`. Attio's 403 codes (`unauthorized`,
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
  attribute read; a value missing one is left empty with a warning naming the
  record id and slug. A record whose `workspace_id` or `object_id` is not the
  workspace's object fails the read.
- Deals are off by default in Attio: no `deals` in `GET /v2/objects` warns
  and still imports companies and people, with no deals requests.
- After the last read the client resolves the user's `attio` connection
  again and hands the inventory on only if it is still enabled
  (`NotConnected`) and on the same vendor account
  (`ApiHandle::uses_same_credential`, else `ConnectionChanged`), so a plan is
  never staged from an account the user replaced mid-read.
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
- The importer is off behind `enable-attio-import` in `crates/import` and
  the web.

## Related

- Rules: `.agents/rules/observability.md` · Crates: `crates/import_hubspot`,
  `crates/import_tracker`
