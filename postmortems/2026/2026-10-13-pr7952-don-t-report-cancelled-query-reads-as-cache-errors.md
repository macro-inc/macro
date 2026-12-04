---
pr: 7952
title: "fix(cache): don't report cancelled query reads as cache errors"
date: 2026-10-13
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/document-query-reader.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/document-query-reader.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
severity: user-facing
source: backfilled
---

# fix(cache): don't report cancelled query reads as cache errors

[#7952](https://github.com/macro-inc/macro/pull/7952), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `document-query-reader.ts` throws a typed `QueryReadInvalidatedError`, in the same style as `CacheNavigationError`.
- `normalized-cache-exchange.ts` skips reporting that error at the four document-read call sites: `readThenRoute`, `emitWatchedQuery`, `emitAffectedWhileNetworkBound`, and the reread after a network result is written.
- Real cache errors on stale reads still report. That's why this uses a typed error instead of moving the `isCurrentRead()` check ahead of `onCacheError`.

## How it was found

_not recorded_

## Prevention

- New exchange tests cover a read cancelled by teardown, a read cancelled by a generation change, and a watched reread cancelled by teardown. All three fail on main, reporting `QueryReadInvalidatedError`, and pass with this change.
- vitest for `src/lib/graphql-cache`, `src/lib/service-clients/service-storage` and `src/lib/urql-solid`: 1064 passed.
- `just check` and `bun run check` (tsc, cache schema checks, biome) pass.
- Not checked in a browser. The change only affects console and telemetry output, and the race depends on timing during page load. After deploy, the PostHog log count for this message should drop to zero.

## Prior art

_not recorded_
