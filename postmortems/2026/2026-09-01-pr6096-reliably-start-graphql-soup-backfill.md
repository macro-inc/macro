---
pr: 6096
title: "fix(web): reliably start GraphQL soup backfill"
date: 2026-09-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
severity: user-facing
source: backfilled
---

# fix(web): reliably start GraphQL soup backfill

[#6096](https://github.com/macro-inc/macro/pull/6096), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes a race that can occur which fails to run the backfill if the cache host is not yet initialized. We also add more telemetry to the backfill progress

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/backfill.test.tsx`

## Prior art

_not recorded_
