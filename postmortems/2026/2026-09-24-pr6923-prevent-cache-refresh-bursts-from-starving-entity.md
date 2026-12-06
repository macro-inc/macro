---
pr: 6923
title: "fix(command): prevent cache refresh bursts from starving entity results"
date: 2026-09-24
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(command): prevent cache refresh bursts from starving entity results

[#6923](https://github.com/macro-inc/macro/pull/6923), merged 2026-09-24.

## Symptom

During cache refresh bursts, entity results could stay pending or appear empty in the command menu.

## Root cause

Cache events could continually restart in-flight entity reads.

## Fix

`subscribe-to-visible-cache-changes.ts` lets a refresh finish before processing a queued follow-up. Quick Access preserves an in-flight read for the same query, and `CommandMenu.tsx` shows pending status.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts`, `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`, and `apps/web/src/features/command/useCommandItems.test.ts` cover coalescing and pending reads.

## Prior art

None found.
