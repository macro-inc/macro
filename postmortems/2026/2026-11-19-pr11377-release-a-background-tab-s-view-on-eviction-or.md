---
pr: 11377
title: "fix(split-layout): release a background tab's view on eviction or close"
date: 2026-11-19
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/parked-split-discard.test.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
severity: user-facing
source: backfilled
---

# fix(split-layout): release a background tab's view on eviction or close

[#11377](https://github.com/macro-inc/macro/pull/11377), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Desktop tabs keep up to `MAX_PARKED_TABS` background tabs mounted. When a tab
past that limit was evicted, or a background tab was closed, the router
discarded its panes, but the split layout kept each pane's split state, its
entry-state captor, content listener and panel ref. Those kept the view's
closures and DOM alive, so every eviction leaked one tab's view.

`dropSplit` returned early for any split not in the open list. That guard
predates parking; when parked splits moved to their own list, a parked split
whose pane was discarded hit the guard and was never forgotten.

Task: https://macro.com/app/task/01a1ee02-a30e-7251-a645-1c8aa69baa5b

## Fix

- `layoutManager.ts`: `dropSplit` also forgets a split that is in the parked
  list. It runs only from the cleanup of a pane the router stops retaining, so
  tabs that are still parked keep their state. `SplitEvent.Remove` is still sent
  only for open splits, because its listener (the focus tracker) picks the next
  split by the removed split's index.
- `SplitLayout.tsx`: the panel ref cleanup also reruns when the retained panes
  change, since discarding a parked split changes no open split.
- Tests: a split-layout test parks a pane through `openLayout` and discards
  it; tab-layer tests open 15 tabs and check the number of retained split states
  stops at the live tab plus 5 parked ones (before the fix it grew by one per
  eviction, 7 to 16), and that closing a background tab drops its split. The
  tab-layer harness now unmounts before clearing the tab manager, which otherwise
  mounted a tabless layer after the `ResizeObserver` stub was gone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/parked-split-discard.test.ts`
- `apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx`

## Prior art

_not recorded_
