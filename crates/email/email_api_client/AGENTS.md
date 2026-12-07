# email_api_client

Provider-neutral contracts for email providers (sync, send, tokens, rate
limits) plus the Gmail and Outlook (Microsoft Graph) adapters, including
Outlook calendar. Macro's email domain is `crates/email`; storage is
`crates/email/email_db_client`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Label rename is a separate Gmail capability (`MailboxLabelRenameClient`);
  it uses `RenameLabel` quota and changes only the display name.
- Every provider call holds a `ProviderRequestGate` permit and finishes it
  with its error, so a provider rate limit cools the mailbox for every caller:
  new methods go through `read_with_token`/`call_with_token`, and paginated
  reads stay page-level ports. Reads retry once with a fresh token on
  `AuthRequired`; writes never retry.
- A gate names the limit that refused a request with `RateLimitRefusal::by`,
  which becomes `RateLimitOrigin::Gate(limit)`; `EmailApiClientServiceImpl`
  logs refusals at DEBUG, and the gate itself decides which to report louder.
- The `Import` budget (`outbound/src/microsoft_gate.rs`) stays below the
  shared limits so imports never starve calendar and live sync; the 90 s
  permit lease frees a crashed caller's slot and is never a retry delay.
- New Graph calls go through `outbound/src/outlook/transport.rs`, never the
  raw client: Graph answers a bodyless POST/PATCH without
  `Content-Length: 0` with 411.
- `outlook.graph_request` is the telemetry contract `infra/stacks/monitoring`
  reads: record `graph.error_code`, never messages or bodies (they quote
  mail); `url.template` comes from `outbound/src/outlook/route.rs`, which
  drops ids; numeric fields are `i64`.
- Never put `$top` on a delta request: Graph caps the whole round and never
  lists the rest. Use `Prefer: odata.maxpagesize`.
- Raise `READER_REVISION` when a change lets a fresh round read mail or events
  an older one missed
  ([folder reimport runbook](../../../docs/runbooks/outlook-folder-reimport.md)).
- The calendar normalizer fails with `Rejected` naming a literal Graph path,
  skipping one event without logging content; a new instance property joins
  `INSTANCE_PROPERTIES` (`$select`). `calendar/zones.rs` is CLDR's
  `windowsZones.xml`: never add a zone `vendor/chrono-tz` lacks.
- A draft's `content_fingerprint` is compared across deploys; never change how
  it is computed. A clipped Teams-block parse refuses the write, never
  truncates it.
- `MicrosoftGraphUrl` points Outlook clients at `crates/testing/outlook_emulator`;
  continuation links are followed only on the root's origin.
- Undated provider drafts use creation time for All Mail eligibility; spam,
  junk and trash stay excluded. Keep ingestion, recomputation and cached
  projections aligned.

## Checks

- `cargo test -p email_api_client_core -p email_api_client_outbound --all-features`; the Outlook calendar
  mutation tests need the local test database
  ([database development](../../../docs/development/database.md)).
