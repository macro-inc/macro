---
pr: 5445
title: "fix(web): preserve soup rows with a Solid store"
date: 2026-08-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/create-soup-state.test.ts"
  - "apps/web/src/features/next-soup/create-soup-state.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(web): preserve soup rows with a Solid store

[#5445](https://github.com/macro-inc/macro/pull/5445), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This is an alternative implementation of #5429 which instead uses solid-store to track row equality. The main goal here is to reduce re-renders on unchanged rows due to object equality changing

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/create-soup-state.test.ts`

## Prior art

_not recorded_
