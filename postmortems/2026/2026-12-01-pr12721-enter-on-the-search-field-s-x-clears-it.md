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
source: enriched
---

# fix(search): Enter on the Search field's x clears it

[#12721](https://github.com/macro-inc/macro/pull/12721), merged 2026-12-01.

## Symptom

Pressing Enter on the Search field's focused clear button could open the highlighted result instead.

## Root cause

The split Enter handler captured the key before the focused button received it, and the button did not declare ownership of Enter.

## Fix

`SearchbarInput` in `soup-view-search-bar.tsx` marks the clear button with `data-owns-enter`. The existing view hotkey yields to that control.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts` covers Enter on the focused clear button.

## Prior art

None found.
