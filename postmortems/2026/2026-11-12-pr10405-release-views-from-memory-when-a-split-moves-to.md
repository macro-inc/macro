---
pr: 10405
title: "fix(split-layout): release views from memory when a split moves to another view"
date: 2026-11-12
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/utils/createOwnedSlots.test.ts"
  - "apps/web/src/components/app/split-layout/utils/createOwnedSlots.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): release views from memory when a split moves to another view

[#10405](https://github.com/macro-inc/macro/pull/10405), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Views the user has left stay in memory. Walking a fresh tab through six views three times left it holding the DOM and reactive state of views that were no longer on screen: a heap snapshot showed 39,339 disposed computations still strongly referenced, and every one of them was reachable through one object, the split panel's owned-slot registry.

Views create their list controller, data source and hotkeys with `withSplitPanelOwner`, which puts them in a root owned by the panel so they outlive the view: an email opened from a list still pages through that list after the list unmounts. A slot was only disposed when another view claimed the same name or the panel closed. Names differ between views (`list:activation`, `list:navigation-source`, ...), so a slot from Tasks or Mail stayed when the user went to Home. Its disposer closes over the view that created it, which keeps that whole view alive.

On a phone (WebKit), sampling about 150 elements of each view before leaving it and forcing collections after each pass through six tabs, 177 to 270 sampled elements from departed views were still alive without this change. With it, 5 to 7 were, across nine passes.

## Fix

A slot now also ends when the split moves to another view. The split's view is the component it shows, or the nearest one behind its content in history, so a detail opened from a list still counts as that list and keeps its slots.

```
mail list ──open──▶ email detail ──link──▶ document      view = mail   slots kept
mail list ──nav───▶ home                                  view = home   mail's slots dropped
```

Each slot records the view at creation. An effect on the panel's view disposes the slots recorded for any other view; it runs after the new view has mounted and claimed its own slots.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/utils/createOwnedSlots.test.ts`

## Prior art

_not recorded_
