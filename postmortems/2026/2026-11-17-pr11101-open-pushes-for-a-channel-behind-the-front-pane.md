---
pr: 11101
title: "fix(split-layout): open pushes for a channel behind the front pane"
date: 2026-11-17
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts"
severity: user-facing
source: enriched
---

# fix(split-layout): open pushes for a channel behind the front pane

[#11101](https://github.com/macro-inc/macro/pull/11101), merged 2026-11-17.

## Symptom

On iOS, a push tap could fail when its channel was open behind the front pane, logging a stack overflow and showing a failure toast.

## Root cause

`bringToFront` re-entered `activateSplit` before the router's reordered panes reached layout state. In a batch or while the router was busy, the recursive call still saw a covered split.

## Fix

`layoutManager.ts` requests the router move and calls `setActiveSplit` directly. It targets the end of the current pane list so a deferred move can still land at the front.

## How it was found

Production notification-navigation logs recorded `Maximum call stack size exceeded` for warm push taps.

## Prevention

`apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts` covers deferred reorder cases. `apps/web/src/features/notifications/tests/channel-notification-navigation.test.ts` reproduces the warm native tap.

## Prior art

None found.
