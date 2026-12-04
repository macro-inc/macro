---
pr: 9096
title: "fix(email): preserve inbox rows while cache metadata loads"
date: 2026-10-29
area: "email"
crates:
  - "cache-wasm"
  - "client"
  - "soup_filter_cache_adapter"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/harness.tsx"
  - "apps/web/src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-state.ts"
  - "apps/web/src/lib/queries/soup/graphql/read-soup-page.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-thread-sort.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/soup.rs"
  - "crates/client/cache-wasm/AGENTS.md"
  - "crates/client/cache-wasm/src/shell.rs"
  - "crates/soup_filter_cache_adapter/AGENTS.md"
  - "crates/soup_filter_cache_adapter/src/mail.rs"
  - "crates/soup_filter_cache_adapter/src/mail/retention.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/drafts.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/reconciliation.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test/retention.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): preserve inbox rows while cache metadata loads

[#9096](https://github.com/macro-inc/macro/pull/9096), merged 2026-10-29.

## Symptom

Email rows could disappear when Mail switched from a fetched page to the cache. Cold tabs could show an empty list before the request finished.

## Root cause

The Mail projection treated incomplete local membership and previews as proof that rows were absent. Retaining entire old snapshots could hide live state or restore invalidated membership.

## Fix

The Mail adapter reconciles same-query fetched membership with cache evidence and keeps unknown members without overwriting live flags. It rejects older membership explicitly invalidated by a newer page and keeps cold tabs loading until the request settles.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts` and `apps/web/src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts` cover projection and handoff.

## Prior art

None found.
