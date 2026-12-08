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
source: enriched
---

# fix(web): reliably start GraphQL soup backfill

[#6096](https://github.com/macro-inc/macro/pull/6096), merged 2026-09-01.

## Symptom

The GraphQL Soup backfill could fail to start during initialization.

## Root cause

The startup path could check for the cache host before it was initialized and skip the
backfill.

## Fix

`apps/web/src/lib/queries/soup/backfill.ts` updates the startup gate so the job can
start once its dependencies are available. It adds telemetry for backfill lifecycle
state and page progress.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/backfill.test.tsx` updates startup coverage and checks
telemetry and warning behavior for a failed lane.

## Prior art

None found.
