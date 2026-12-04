---
pr: 2879
title: "fix(soup): navigation scroll weird on small heights"
date: 2026-04-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(soup): navigation scroll weird on small heights

[#2879](https://github.com/macro-inc/macro/pull/2879), merged 2026-04-27.

## Symptom

Keyboard navigation in Soup scrolled awkwardly in short panes.

## Root cause

`useSoupNavigationHotkeys` added or subtracted three rows from the selected index before asking the virtualizer to scroll.

## Fix

Remove the context offset logic in `use-soup-navigation-hotkeys.ts`. The virtualizer scrolls to the selected row's index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
