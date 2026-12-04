---
pr: 6099
title: "fix(web): key recent channel rows by entity id"
date: 2026-09-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/sidebar/channels-recent-widget.tsx"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
severity: user-facing
source: backfilled
---

# fix(web): key recent channel rows by entity id

[#6099](https://github.com/macro-inc/macro/pull/6099), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue where channel rows were compared by referential equality rather than Id

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/backfill.test.tsx`

## Prior art

_not recorded_
