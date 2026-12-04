---
pr: 2841
title: "fix(ui): keep filter search input focused when submenu is open"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: backfilled
---

# fix(ui): keep filter search input focused when submenu is open

[#2841](https://github.com/macro-inc/macro/pull/2841), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

`createSelectableCollection` inside Kobalte's menu schedules `setTimeout(tryAutoFocus, 0)` on mount. With an empty menu collection, `tryAutoFocus` falls back to `focusWithoutScrolling(refEl)` which focuses the SubContent div. The previous one-shot `onFocusIn` handler focused the input on the first `focusin`, then Kobalte's deferred timer re-focused SubContent, so the caret briefly flashed in the input and disappeared.

## Fix

- Fixes cursor flash/disappear in the search filter submenu (Filter → Channels → In/From/Assignee).
- Redirects `focusin` on `DropdownMenu.SubContent` to the inner `Combobox.Input` whenever focus lands on the SubContent container itself — this wins against Kobalte's deferred `tryAutoFocus` that focuses SubContent when the menu has no items of its own (true here — the Combobox owns the items).
- Behavior is consistent for hover and keyboard: opening the sub focuses the search input and keeps it focused.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
