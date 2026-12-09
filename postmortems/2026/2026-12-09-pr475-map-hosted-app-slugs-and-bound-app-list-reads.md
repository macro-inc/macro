---
pr: 475
title: "fix(connectors): map hosted app slugs and bound app-list reads"
date: 2026-12-09
area: "connectors"
crates:
  - "connectors"
paths:
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/outbound/AGENTS.md"
  - "crates/integrations/connectors/outbound/src/composio/api.rs"
  - "crates/integrations/connectors/outbound/src/composio/api/test.rs"
  - "crates/integrations/connectors/outbound/src/composio/apps.rs"
  - "crates/integrations/connectors/outbound/src/composio/apps/test.rs"
  - "crates/integrations/connectors/outbound/src/composio/links.rs"
  - "crates/integrations/connectors/outbound/src/composio/models.rs"
  - "crates/integrations/connectors/outbound/src/composio/models/test.rs"
  - "crates/integrations/connectors/outbound/src/composio.rs"
  - "crates/integrations/connectors/outbound/src/composio/source.rs"
  - "crates/integrations/connectors/outbound/src/composio/source/test.rs"
  - "crates/integrations/connectors/outbound/src/composition.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test/composio.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test/nango.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test.rs"
  - "crates/integrations/connectors/outbound/src/hosted_apps.rs"
  - "crates/integrations/connectors/outbound/src/hosted_apps/test.rs"
  - "crates/integrations/connectors/outbound/src/nango/api.rs"
  - "crates/integrations/connectors/outbound/src/nango/apps.rs"
  - "crates/integrations/connectors/outbound/src/nango/apps/test.rs"
  - "crates/integrations/connectors/outbound/src/nango/models.rs"
  - "crates/integrations/connectors/outbound/src/nango/source/test.rs"
  - "docs/runbooks/composio.md"
  - "docs/runbooks/nango.md"
  - "postmortems/2026/2026-12-09-pr475-map-hosted-app-slugs-and-bound-app-list-reads.md"
severity: user-facing
source: written
---

# fix(connectors): map hosted app slugs and bound app-list reads

[#475](https://github.com/macro-inc/macro-internal/pull/475).

## Symptom

Not yet seen by users (both sources are behind flags). Under `composio` an
app like Google Drive would list twice (the connector's and Composio's
`googledrive`); a user on `composio` without `nango` could not connect
Microsoft Teams; a hanging vendor stalled every resolution for a flagged
user up to 30 s; a large proxied answer was read whole into memory; and a
Composio connect could finish on an older account before the user consented.

## Root cause

The hosted catalogs keyed apps by the vendor's slug (`ConnectorId::parse` of
the toolkit or provider), so they never matched Macro's id. Composio's
process-wide skip included Nango, a flag-dependent source. App-list reads
had only the HTTP client's 30 s timeout and cached no failure. Composio's
proxy parsed `response.json()` with no cap. `complete_connect` took the
newest active account, whatever link made it.

## Fix

`MacroAppIds` names a vendor slug by a per-source alias table, then Macro's
id, then a squashed match against shipped ids. Composio's catalog skips only
the GitHub link and the connector; `counted_source` picks Nango or Composio
per user. `AppsCache` reads once at a time, bounds reads at 3 s and keeps a
failure as no apps for 15 s; `snapshot_of` reads both lists together.
Composio's proxy reads in chunks up to the shared 16 MiB `API_BODY_LIMIT`.
`start_connect` keeps the link's account in Redis and `complete_connect`
accepts only it. Account statuses page; the API key goes only to an https
`composio.dev` MCP URL.

## How it was found

Code review of the merged PRs that added the sources.

## Prevention

Tests in `composio/apps/test.rs`, `nango/apps/test.rs`, `hosted_apps/test.rs`
(slug mapping, timeouts and retry window with paused time and call counts),
`fake/service_test/composio.rs` (Teams by flags), `composio/api/test.rs`
(body limit, paging, key host) and `composio/source/test.rs` (only the link's
account completes).

## Prior art

- [#212](https://github.com/macro-inc/macro-internal/pull/212): app ids and vendor provider ids differ (`google_drive` against `google`); map between them explicitly.
- [#222](https://github.com/macro-inc/macro-internal/pull/222): an unreadable vendor catalog must not fail a listing; it added no timeout or failure cache, which this adds for hosted sources.
- [#8042](https://github.com/macro-inc/macro/pull/8042): separate sources listing their own connectors gave duplicates; one shared selection policy fixed it.
- [#8934](https://github.com/macro-inc/macro/pull/8934): connect recovery by recency can pick the wrong account; tie completion to the flow.
