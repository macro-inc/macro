---
pr: 8905
title: "fix(cache): complete reads across owner replacement"
date: 2026-10-27
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/replacement-read.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(cache): complete reads across owner replacement

[#8905](https://github.com/macro-inc/macro/pull/8905), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Why
Generation invalidation could discard the only result of an active query while urql continued deduplicating its pending key, stranding the caller.

What
Retry still-current operation and watched snapshots once inside the exchange, retaining teardown and newer-result fences. Preserve network forwarding state and cache-only policy across the retry. Add focused regressions, a real-worker parked-query browser case, and anonymous retry timing. Update cache and navigation guidance. Mutation replay, ownership, and storage recovery policy are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/replacement-read.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts`

## Prior art

_not recorded_
