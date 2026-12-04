---
pr: 12721
title: "fix(search): Enter on the Search field's x clears it"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
severity: user-facing
source: backfilled
---

# fix(search): Enter on the Search field's x clears it

[#12721](https://github.com/macro-inc/macro/pull/12721), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

With a result highlighted in the Search view, Tab to the field's x and Enter opened that result instead of clearing the field, because the view's Enter hotkey runs from the document's capture phase before the focused button hears the key. The x now carries `data-owns-enter`, which that hotkey already leaves to the control (as the reminder and more-chats buttons do); the command menu's Search for already cleared, since its results only take Enter typed in the field.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
