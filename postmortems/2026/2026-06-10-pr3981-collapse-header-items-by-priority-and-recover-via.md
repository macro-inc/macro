---
pr: 3981
title: "fix(split-layout): collapse header items by priority and recover via trial-expand"
date: 2026-06-10
area: "split-layout"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/components/CollapsibleHeaderItem.tsx"
  - "js/app/packages/app/component/split-layout/context.ts"
  - "js/app/packages/app/component/split-layout/layoutUtils.ts"
  - "js/app/packages/app/component/split-layout/utils/createHeaderCollapser.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): collapse header items by priority and recover via trial-expand

[#3981](https://github.com/macro-inc/macro/pull/3981), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Selecting a single inbox widened the inbox selector label, which made the header collapser collapse the whole top bar (tabs, compose, search) and latch there permanently, since it only un-collapsed on panel growth. The collapser now collapses items one at a time by their declared priority and recovers via a silent pre-paint trial expansion, so the bar restores itself when the selection (or panel size) frees up space.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
