---
pr: 5171
title: "fix: keep soup preview open while a tab switch is still fetching"
date: 2026-07-24
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.ts"
severity: user-facing
source: backfilled
---

# fix: keep soup preview open while a tab switch is still fetching

[#5171](https://github.com/macro-inc/macro/pull/5171), merged 2026-07-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the inbox soup view closing the preview split when selecting the Noise tab, and resets the preview viewer when a tab switch clears the selection (macro-2633).

**Root cause:** `useSoupPreviewAvailability` disengages the Preview Pair when a settled result has no previewable rows, but it only guarded on `source.isLoading()`. During a tab switch, both soup sources keep the previous tab's rows on screen while the next tab's uncached query loads (TanStack `placeholderData` / `createQuerySignal` retaining data across re-executions), so `isLoading` is already false — while those kept rows are simultaneously re-filtered by the next tab's client predicates. Signal rows never match the `noise` predicate (`!signalFilter`), so rows were transiently empty mid-fetch and the hook closed the preview. Signal and All were unaffected (kept rows pass their predicates), and a cached Noise query repopulates rows within the same update cycle — which is why the bug disappeared once the query was cached.

**Fixes:**
- `useSoupPreviewAvailability` now also takes `isFetching` and `isPlaceholderData` and only disengages once nothing is in flight, so only a genuinely settled empty result closes the preview. Both signals are set in the pure/render phase on both data paths, before user effects run, so the guard is deterministic. Adds regression tests for the tab-switch window (verified they fail against the previous implementation).
- New `SplitManager.resetPreviewMode` / `SplitHandle.resetPreview` returns a Preview Pair's Viewer to its empty placeholder by replacing its current entry (mirroring Controller-originated selection navigation). `applyTabPreset` calls it unless the focused row survives into the new tab (row focus follows surviving row ids in `soup.setRows`), so e.g. Signal → All keeps the previewed entity while Signal → Noise shows the empty preview instead of lingering on the old tab's entity.

Session: https://claude.ai/code/e8019bc0-97b5-5938-b585-a2a195a8b367

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.test.ts`

## Prior art

_not recorded_
