---
pr: 4122
title: "fix(soup): keep websocket entity updates out of non-matching grouped views"
date: 2026-06-16
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/normalized-cache/grouped-operations.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: enriched
---

# fix(soup): keep websocket entity updates out of non-matching grouped views

[#4122](https://github.com/macro-inc/macro/pull/4122), merged 2026-06-16.

## Symptom

A websocket update could insert an email into a grouped Tasks view.

## Root cause

`syncGroupedParents` in `normalized-cache/grouped-operations.ts` computed entity memberships without applying the grouped query's `meta.itemFilter`.

## Fix

A nonmatching item now supplies an empty group list to membership reconciliation. That prevents insertion into unrelated groups and removes membership already present there.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/soup/normalized-cache/operations.test.ts` verifies that filtered entities are excluded from new groups and removed from existing ones.

## Prior art

None found.
