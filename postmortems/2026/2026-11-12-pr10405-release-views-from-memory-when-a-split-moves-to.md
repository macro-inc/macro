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
source: enriched
---

# fix(split-layout): release views from memory when a split moves to another view

[#10405](https://github.com/macro-inc/macro/pull/10405), merged 2026-11-12.

## Symptom

Navigating among views in one split retained the DOM and reactive state of departed views.

## Root cause

The split panel's owned slots were disposed only when a slot name was reused or the panel closed, so distinct view slots kept references after navigation.

## Fix

Tag each owner slot with its view in `createOwnedSlots.ts` and dispose slots when that view changes. Derive the view from split history so a detail can still use list slots while remaining in the same view.

## How it was found

Heap snapshots found disposed computations retained through the panel's owned-slot registry.

## Prevention

Add view-lifetime and collection cases in `createOwnedSlots.test.ts`.

## Prior art

None found.
