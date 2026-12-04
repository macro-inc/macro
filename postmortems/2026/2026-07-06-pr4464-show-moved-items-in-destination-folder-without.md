---
pr: 4464
title: "fix(soup): show moved items in destination folder without hard refresh"
date: 2026-07-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/bulk-edit-entity/BulkMoveToProjectView.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/queries/soup/normalized-cache/index.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(soup): show moved items in destination folder without hard refresh

[#4464](https://github.com/macro-inc/macro/pull/4464), merged 2026-07-06.

## Symptom

Moving an item (e.g. an email) into a project/folder via the CmdK "Move to folder" flow didn't make it appear in the destination folder until a hard refresh.

Separately, typing in the move-to-folder modal's search box could freeze the entire app.

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
