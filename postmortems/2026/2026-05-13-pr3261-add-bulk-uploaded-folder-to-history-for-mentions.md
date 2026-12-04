---
pr: 3261
title: "fix(upload): add bulk-uploaded folder to history for mentions"
date: 2026-05-13
area: "upload"
crates: []
paths:
  - "js/app/packages/app/util/handleFileUpload.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.test.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(upload): add bulk-uploaded folder to history for mentions

[#3261](https://github.com/macro-inc/macro/pull/3261), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After a bulk folder upload completes, also add the new project to user history so it shows up in QuickAccess and the MentionsMenu immediately without needing a refresh.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
