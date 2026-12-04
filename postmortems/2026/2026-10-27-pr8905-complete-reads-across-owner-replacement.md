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
source: enriched
---

# fix(cache): complete reads across owner replacement

[#8905](https://github.com/macro-inc/macro/pull/8905), merged 2026-10-27.

## Symptom

An in-flight GraphQL read could stay pending after the cache engine owner changed.

## Root cause

Generation invalidation discarded the read result while urql still deduplicated that operation key.

## Fix

The normalized cache exchange retries a still-current query or watched read once against the replacement generation. It keeps teardown and supersession fences and preserves network forwarding and cache-only semantics.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/graphql-cache/exchange/replacement-read.test.ts` covers replacement reads. `apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts` covers a parked read with a real worker.

## Prior art

None found.
