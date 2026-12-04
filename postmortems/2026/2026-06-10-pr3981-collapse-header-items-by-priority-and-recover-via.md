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
source: enriched
---

# fix(split-layout): collapse header items by priority and recover via trial-expand

[#3981](https://github.com/macro-inc/macro/pull/3981), merged 2026-06-10.

## Symptom

Choosing a single inbox could collapse the whole header and leave tabs, compose, and search hidden after there was room again.

## Root cause

The longer inbox selector label caused overflow, and `createHeaderCollapser.ts` only attempted recovery after panel growth.

## Fix

The collapser hides registered items one at a time by priority. It tests expansion before paint so a shorter label or a wider panel can restore controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
