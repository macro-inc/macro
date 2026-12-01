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
  `POST /v2/objects/{object}/records/query` with `{limit, offset}`.
- Paging follows Attio's pagination guide
  (<https://docs.attio.com/rest-api/guides/pagination>): a page shorter than
  the limit ends it, the next offset is offset + limit. Records ask for 500
  (the documented default; no larger maximum is documented). A page
  repeating a record already read fails the read. A record created or
  deleted mid-read can shift offsets (`mac-leaq`).
- Rate limits (<https://docs.attio.com/rest-api/guides/rate-limiting>): 100
  reads a second, plus a score-based limit on records queries. A 429 always
  carries `Retry-After` as an HTTP date, which `connectors::ApiResponse::
  retry_after` reads; the shared transport retries a bounded number of times
  and the read ends in `Unavailable`.
- Errors: 401 is `NeedsReauth`, 403 (`auth_error`) is `MissingScope` with the
  scope the read's reference page names, 404 on the deal stages means deals
  are off (a warning; companies and people still import). `Upstream`'s
  `Display` omits Attio's text.
- A field the docs mark required is required in `wire.rs` (`values`, member
  `email_address`, status flags); never `#[serde(default)]` one. Values with
  `active_until` set are history and are skipped.
- Deals are off by default in Attio: no `deals` in `GET /v2/objects` warns
  and still imports companies and people, with no deals requests.
- Warnings and span fields carry ids, slugs and counts only, never names,
  emails, domains or bodies.
- `standin::AttioStandin` (feature `standin`) answers a synthetic workspace
  in the documented shapes, in read order, for other crates' tests. It is
  labelled "Attio REST stand-in (synthetic records, Attio's documented
  shapes) — not Attio"; keep its data synthetic.
- The importer is off behind `enable-attio-import` in `crates/import` and
  the web.

## Related

- Rules: `.agents/rules/observability.md` · Crates: `crates/import_hubspot`,
  `crates/import_tracker`
