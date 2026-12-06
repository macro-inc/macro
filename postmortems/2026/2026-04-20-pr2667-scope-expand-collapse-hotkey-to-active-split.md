---
pr: 2667
title: "fix: scope expand/collapse hotkey to active split"
date: 2026-04-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix: scope expand/collapse hotkey to active split

[#2667](https://github.com/macro-inc/macro/pull/2667), merged 2026-04-20.

## Symptom

With multiple Soup splits open, the expand or collapse shortcut could act on the first
split's row.

## Root cause

`useSoupNavigationHotkeys` looked up the focused entity ID in the entire document, where
the ID could appear in more than one split.

## Fix

`js/app/packages/app/component/next-soup/soup-view/use-soup-navigation-hotkeys.ts` first
locates the split by `splitHandle.id`. It looks for the focused entity only within that
split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2653](https://github.com/macro-inc/macro/pull/2653): Also fixes split navigation and expand or collapse shortcut interactions.
