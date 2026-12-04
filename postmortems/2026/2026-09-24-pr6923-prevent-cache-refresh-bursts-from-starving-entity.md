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
source: backfilled
---

# fix(command): prevent cache refresh bursts from starving entity results

[#6923](https://github.com/macro-inc/macro/pull/6923), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/useCommandItems.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`
- `apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx`
- `apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts`

## Prior art

_not recorded_
