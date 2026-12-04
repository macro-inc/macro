---
pr: 1103
title: "fix: property status updates in soup after block-md change"
date: 2026-01-20
area: "repo"
crates: []
paths:
  - "js/app/packages/queries/properties/bulk.ts"
severity: user-facing
source: enriched
---

# fix: property status updates in soup after block-md change

[#1103](https://github.com/macro-inc/macro/pull/1103), merged 2026-01-20.

## Symptom

After changing a task property and returning to the unified list, the row still showed the old property value.

## Root cause

`useBulkEntityPropertiesQuery` in `js/app/packages/queries/properties/bulk.ts` set `refetchOnMount: false`.

## Fix

`useBulkEntityPropertiesQuery` removes the explicit disable setting. Stale property results can now refresh when the unified list mounts.

## How it was found

The PR documents changing a task property and returning to the unified list.

## Prevention

No new regression test added.

## Prior art

None found.
