# email_api_client

## What it is

Part of Email: provider-neutral contracts and models for email providers
(sync, send, tokens, rate limits), plus the Gmail and Outlook (Microsoft
Graph) outbound adapters, including Outlook calendar.

## Start here

- `src/domain/service.rs`: `EmailApiClientServiceImpl<R, T, L>`, generic over
  repository, token source and request gate; one submodule per capability.
- `src/domain/ports.rs`: `ProviderRequestGate`, `ProviderTokenSource`, and the
  repository traits adapters implement.
- `src/outbound/gmail.rs` (feature `outbound-gmail`), `src/outbound/outlook.rs`
  (feature `outbound-outlook`).
- `src/outbound/outlook/transport.rs`: every Graph call; headers, error
  mapping, `read_json`, one `outlook.graph_request` span per attempt.
- `src/outbound/microsoft_gate.rs`: Redis per-mailbox admission (window,
  slots, cooldown) with `Live`, `LiveQueued` and `Import` budgets.

## Scope

- Not here: Macro's email domain (threads, scheduling) → `crates/email`;
  SQLx storage → `crates/email_db_client`.

## Boundaries

- Used by: `crates/email` (ports only), `services/email_service`,
  `services/calendar_service`.

## Checks

- `cargo test -p email_api_client --all-features`; the Outlook calendar
  mutation tests use `#[sqlx::test]` and need the local test database
  ([database development](../../docs/development/database.md)).

## Gotchas

- `#![deny(missing_docs)]`. Add dependencies as a port plus generic bound,
  not a concrete field.
- Every provider call holds a `ProviderRequestGate` permit and finishes it
  with its error, so a provider rate limit cools the mailbox for every caller:
  new methods go through `read_with_token`/`call_with_token`, and paginated
  reads stay page-level ports (one permit per page). Reads retry once with a
  fresh token on `AuthRequired`; writes never retry.
- The `Import` budget stays below the shared limits so imports never starve
  calendar and live sync; the 90 s permit lease frees a crashed caller's slot
  and is never a retry delay.
- New Graph calls go through `transport.rs` (`request`,
  `conditional_request`, `optional_request`), never the raw client: Graph
  answers a bodyless POST/PATCH without `Content-Length: 0` with 411.
- `outlook.graph_request` is the telemetry contract `infra/stacks/monitoring`
  reads. Record `graph.error_code`, never error messages or response bodies
  (they quote mail); `url.template` comes from
  `src/outbound/outlook/route.rs`, which drops ids; numeric fields are `i64`.
- Never put `$top` on a delta request: Graph treats it as a cap on the whole
  round and never lists the rest. Use `Prefer: odata.maxpagesize`.
- Raise `READER_REVISION` (folder or calendar reader) when a change lets a
  fresh round read mail or events an older one missed
  ([folder reimport runbook](../../docs/runbooks/outlook-folder-reimport.md)).
- The Outlook calendar normalizer fails with `Rejected` naming a literal Graph
  property path, so the sync skips one event without logging content. A new
  instance property must be added to `INSTANCE_PROPERTIES` (`$select`).
- `src/outbound/outlook/calendar/zones.rs` is CLDR's `windowsZones.xml`;
  never add a zone the vendored `vendor/chrono-tz` lacks (writes send local
  times).
- A draft's `content_fingerprint` is stored and compared after deploys; never
  change how it is computed (`a_fingerprint_keeps_its_value_across_releases`).
- Event bodies are stored as Graph returns them. Splitting the Teams block
  (`src/outbound/outlook/calendar/conference_body.rs`) walks the tree once,
  and a clipped parse refuses the write rather than truncating it.
- `MicrosoftGraphUrl` (`OVERRIDE_MICROSOFT_GRAPH_URL`) points every Outlook
  client at `crates/outlook_emulator`; continuation links are followed only on
  the root's origin, so an emulator must serve them.
- Undated drafts use creation time for All Mail eligibility; keep ingestion,
  recomputation and cached projections aligned.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Crates: `crates/outlook_emulator`
