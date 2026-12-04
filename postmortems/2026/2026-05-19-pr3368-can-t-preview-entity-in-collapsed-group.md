---
pr: 3368
title: "fix(soup): can't preview entity in collapsed group"
date: 2026-05-19
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): can't preview entity in collapsed group

[#3368](https://github.com/macro-inc/macro/pull/3368), merged 2026-05-19.

## Symptom

A Soup entity in a collapsed group could not be previewed.

## Root cause

The row builder in `soup-view-context.tsx` skipped entities in collapsed groups, removing them from the row model.

## Fix

Build rows for collapsed groups so the entities remain available to preview logic. In `soup-view.tsx`, gate the rendered entity and load-more rows on group expansion.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
