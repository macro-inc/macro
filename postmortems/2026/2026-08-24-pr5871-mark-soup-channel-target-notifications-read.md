---
pr: 5871
title: "fix(web): mark soup channel target notifications read"
date: 2026-08-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(web): mark soup channel target notifications read

[#5871](https://github.com/macro-inc/macro/pull/5871), merged 2026-08-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fix another issue with mark notification as read, if it exists outside the global source it would fail to mark the specific notification, leaving orphaned unreads

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
