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
source: enriched
---

# fix(upload): add bulk-uploaded folder to history for mentions

[#3261](https://github.com/macro-inc/macro/pull/3261), merged 2026-05-13.

## Symptom

A newly uploaded folder project was missing from Quick Access and the mentions menu until history refreshed.

## Root cause

`useHandleFileUpload` did not refetch user history after a successful bulk upload.

## Fix

`handleFileUpload.ts` calls `refetchHistory` on success. In the Soup cache, `buildSingleEntityFilter` uses the shared base filters and now builds a targeted request for calls.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/soup/normalized-cache/operations.test.ts` checks that the single-entity filter enables only the requested type, including calls.

## Prior art

None found.
