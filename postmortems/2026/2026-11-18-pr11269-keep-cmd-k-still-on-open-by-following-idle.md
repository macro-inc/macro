---
pr: 11269
title: "fix(search): keep Cmd+K still on open by following idle history changes once a minute"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.ts"
  - "apps/web/src/lib/queries/visible-refresh.test.ts"
  - "apps/web/src/lib/queries/visible-refresh.ts"
severity: user-facing
source: backfilled
---

# fix(search): keep Cmd+K still on open by following idle history changes once a minute

[#11269](https://github.com/macro-inc/macro/pull/11269), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

#11222 stopped Quick Access's history and recent-channel lists from rereading the cache while none of its lists read it, and caught up once when one started reading. Opening an empty Cmd+K then read everything it had skipped. That read landed after the first paint, so rows already on screen moved, and the first typed search queued behind it.

## Fix

- **No pause, no catch-up on open.** History and recent channels follow cache changes promptly while a Quick Access list reads the cache, as before, and at most once a minute otherwise. Nothing reads because a list opens; the rows it shows are at most a minute behind the cache.
- **One refresher with a changing spacing.** `createVisibleRefresh` takes a function `intervalMs`, read whenever it schedules a refresh. A later schedule moves a pending refresh earlier when the interval has shrunk. `intervalWhileRead(reading, readingMs)` builds the interval for these two sources.
  - Constant-interval callers time exactly as with the solid-primitives `throttle` this replaces.
  - Using one refresher instead of two keeps the existing rule that a change made during a read gets one follow-up after it. With two refreshers over the same query, each could join the other's in-flight read and drop that change.
- **Contacts unchanged.** The contacts publisher (#11231) still pauses through `subscribeToVisibleCacheChanges`'s `live` and catches up when a picker opens.
- **Docs:** the Quick Access sentence in `apps/web/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx`
- `apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts`
- `apps/web/src/lib/queries/visible-refresh.test.ts`

## Prior art

_not recorded_
