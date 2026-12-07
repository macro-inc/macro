---
pr: 9548
title: "fix(tabs): switch to the background tab holding a selected entity"
date: 2026-11-04
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/tab-layout/tab-manager.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(tabs): switch to the background tab holding a selected entity

[#9548](https://github.com/macro-inc/macro/pull/9548), merged 2026-11-04.

## Symptom

Selecting an item whose preview was open in a background tab could show Content already open without visibly navigating.

## Root cause

Parked tabs stayed mounted and kept their preview claim. Activating the claimed split did not reveal its tab.

## Fix

Route activation through `globalTabManager().revealSplit` in `createPreviewSelectionGuard.ts`. Bring the owning tab forward before focusing its split.

## How it was found

_not recorded_

## Prevention

`createPreviewSelectionGuard.test.tsx` and `tab-layers.test.tsx` cover selecting a preview held by a background tab.

## Prior art

- [#9441](https://github.com/macro-inc/macro/pull/9441): kept background tabs mounted, which also preserved their selection claims.
