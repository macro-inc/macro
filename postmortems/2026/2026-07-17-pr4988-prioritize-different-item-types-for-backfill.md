---
pr: 4988
title: "fix: prioritize different item types for backfill"
date: 2026-07-17
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: backfilled
---

# fix: prioritize different item types for backfill

[#4988](https://github.com/macro-inc/macro/pull/4988), merged 2026-07-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This is so we can load things like documents/tasks at the same time as emails and other items. This prevents us waiting for things like calls from blocking the backfill of more important items like documents

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
