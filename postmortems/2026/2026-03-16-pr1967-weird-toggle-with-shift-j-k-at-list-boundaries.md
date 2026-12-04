---
pr: 1967
title: "fix(soup): weird toggle with shift+j/k at list boundaries"
date: 2026-03-16
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(soup): weird toggle with shift+j/k at list boundaries

[#1967](https://github.com/macro-inc/macro/pull/1967), merged 2026-03-16.

## Symptom

Shift+J or Shift+K could toggle the focused row at the bottom or top of the soup list.

## Root cause

`peekOffset` clamps at the boundaries and returns the current row. `useSoupNavigationHotkeys` treated that row as a different target.

## Fix

Compare `nextRow.id` with the focused entity ID in `use-soup-navigation-hotkeys.ts`. Consume the shortcut without toggling selection when the IDs match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
