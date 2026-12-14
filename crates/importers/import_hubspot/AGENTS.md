# import_hubspot

Read-only HubSpot CRM inventory (portal, owners, deal pipelines, companies,
contacts, deals, custom property names) for the reviewed workspace importer in
`crates/importers/import`, which owns planning, authorization, approval and writes. Reads
go through the user's `hubspot` connection and the shared paced, retried
transport in `import_tracker_outbound::connection`. `outbound/src/client.rs`
holds `HubspotRead` (the closed set of requests); `client/fixtures/` holds
real-shaped answers. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p import_hubspot_core -p import_hubspot_outbound`

## Gotchas

- Never accept request paths from callers; every URL comes from `HubspotRead`
  on `api.hubapi.com`. Inventory never writes to HubSpot.
- List endpoints only, never the search API: search caps at 10,000 results
  and 4 requests per second.
- Paging is complete or an error: a repeated `after` cursor fails the read.
  Unreadable records are skipped with a warning, never silently.
- A 403 names the scope the read needs (`HubspotRead::scope`); a 401 means
  the grant must be reconnected. Property schemas are optional: a refusal
  there only warns.
- Primary company links: v3 inline type `contact_to_company`/`deal_to_company`
  (the `_unlabeled` types are not primary); v4 HubSpot-defined type ids 1 and 5.
- Warnings carry record ids only, never names, emails or domains.
