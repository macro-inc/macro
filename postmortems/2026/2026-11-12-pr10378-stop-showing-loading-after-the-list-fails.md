---
pr: 10378
title: "fix(saved-views): stop showing loading after the list fails"
date: 2026-11-12
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/queries/saved-views.test.ts"
  - "apps/web/src/features/saved-views/queries/saved-views.ts"
severity: user-facing
source: backfilled
---

# fix(saved-views): stop showing loading after the list fails

[#10378](https://github.com/macro-inc/macro/pull/10378), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After the saved views list query failed, `useSavedViews().loading()` stayed true because its viewer check (`data?.viewerId !== viewerId`) compares against data that never arrived, so the Email and Tasks sidebars showed 'Loading views…' next to 'Retry loading views'. The list now reports not loading once the query has an error.

Fixes https://github.com/macro-inc/macro/issues/10375

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/saved-views/queries/saved-views.test.ts`

## Prior art

_not recorded_
