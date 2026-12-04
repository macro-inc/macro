---
pr: 13058
title: "fix(split-layout): focus the split a shift-click reuses"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts"
  - "apps/web/src/components/app/split-layout/focus-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(split-layout): focus the split a shift-click reuses

[#13058](https://github.com/macro-inc/macro/pull/13058), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Shift-clicking a row whose item another split already shows opens no duplicate and makes that split active, but keyboard focus stays in the list that was clicked. The active split then has no focus, and the clicked list ignores its keys because its split is no longer active. Nothing responds until the person clicks into a split.

## Fix

The split layer reuses a view that `findOpenView` finds in two places: `openWithSplit`'s reuse branch and `createNewSplit`'s existing-view branch. Every list's shift-click and new-split open goes through the first, by way of `openEntityInSplitFromUnifiedList` (Notifications, Home, Search, Drive and the other lists). Both now bring the view forward with focus: activate it, then, once the event that asked for the open is over, send `ReturnFocus`, which the split focus tracker answers by focusing the active split's last focused element, or its panel. The wait matters for rows that open on mousedown, such as the Agents sidebar, because the browser focuses the pressed row after the handler returns. A view that can't be activated, such as one in a popover, is left as it was.

This matches what a new split does, since it takes focus when it is inserted, and what the preview guard's explicit open (`{ focus: true }`) does. Touch devices only activate, as the guard does, so restoring focus to an editor can't raise the on-screen keyboard. An open that asks not to activate is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts`
- `apps/web/src/components/app/split-layout/tests/reuse-focus.test.tsx`

## Prior art

_not recorded_
