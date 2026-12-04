---
pr: 2952
title: "fix(properties): assignee menu rows overlapping when searching"
date: 2026-04-29
area: "properties"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
severity: user-facing
source: backfilled
---

# fix(properties): assignee menu rows overlapping when searching

[#2952](https://github.com/macro-inc/macro/pull/2952), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Replaces the `virtua` VList in the assignee/entity picker with a plain scrollable `<For>`. The list is bounded at 50 items (20 during search), so virtualization wasn't needed and was the source of row-overlap glitches when data swapped during search. Keyboard scroll-into-view now uses `querySelector` on the scroll container via `data-entity-index`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
