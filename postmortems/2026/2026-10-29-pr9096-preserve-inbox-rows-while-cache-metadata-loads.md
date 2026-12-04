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
source: backfilled
---

# fix(email): preserve inbox rows while cache metadata loads

[#9096](https://github.com/macro-inc/macro/pull/9096), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Email rows can disappear when a fetched list hands off to a cache whose Mail metadata or canonical previews are incomplete. Retaining entire server snapshots also hides subsequent read and archive changes. Cold Mail tabs can report an empty list before the first query completes.

## Fix

- Reconcile same-query server membership with the Mail index, retaining unknown rows while rejecting nonmembers proved by complete projections or known live flags.
- Prevent older view snapshots from restoring membership that a newer authoritative page explicitly invalidated; preserve pending optimistic edits.
- Preserve view-specific preview fields while reading read, archive, and signal state independently of preview hydration.
- Keep mutation recovery refreshes enabled for retained rows and older native hosts that cannot report retention.
- Merge continuation pages through the indexed cursor before publication; react to server membership replacements even at the same local revision.
- Classify baseline rows outside the indexed window so indexed rows do not consume the baseline limit. Return to live server pages when the baseline exceeds that limit.
- Keep cold empty Mail tabs loading until the first query settles, while preserving immediate cached rows and offline, cache-only, and background-refresh behavior. Cover the transition with unit tests and a real worker/browser regression.
- Cover incomplete-row actions, commit, rollback, undo, compound predicates, legacy-host refreshes, pagination, and size boundaries with regression tests. Document the cache ownership and fallback contracts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/queries/soup/graphql/browser-test/harness.tsx`
- `apps/web/src/lib/queries/soup/graphql/browser-test/mail-flicker.browser.e2e.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`

## Prior art

_not recorded_
