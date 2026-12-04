---
pr: 4562
title: "fix(soup): apply context menu actions to full multi-selection"
date: 2026-07-07
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-context-menu.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): apply context menu actions to full multi-selection

[#4562](https://github.com/macro-inc/macro/pull/4562), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Right-clicking a row in next-soup while multiple rows were selected only performed the chosen action on the right-clicked row, ignoring the rest of the selection.

`SoupEntityContextMenu` always rendered `SoupEntityActionsMenu` with just the right-clicked entity, even though the actions menu and `buildActionGroups` already fully support multiple entities (this is how cmd+k and the selection toolbar do bulk actions).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
