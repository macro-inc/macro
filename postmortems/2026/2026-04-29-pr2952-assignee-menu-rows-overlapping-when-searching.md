---
pr: 2952
title: "fix(properties): assignee menu rows overlapping when searching"
date: 2026-04-29
area: "properties"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
severity: user-facing
source: enriched
---

# fix(properties): assignee menu rows overlapping when searching

[#2952](https://github.com/macro-inc/macro/pull/2952), merged 2026-04-29.

## Symptom

Rows in the assignee picker could overlap when typing a search.

## Root cause

`PropertyEntitySelector.tsx` used a Virtua `VList` while swapping the results during search.

## Fix

`PropertyEntitySelector` renders the bounded result set in a plain scrollable list. Keyboard navigation looks up the active row by `data-entity-index` to scroll it into view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
