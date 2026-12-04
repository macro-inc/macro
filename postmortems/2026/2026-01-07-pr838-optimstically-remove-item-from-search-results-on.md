---
pr: 838
title: "fix: optimstically remove item from search results on delete"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/queries/dss.ts"
severity: user-facing
source: backfilled
---

# fix: optimstically remove item from search results on delete

[#838](https://github.com/macro-inc/macro/pull/838), merged 2026-01-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

removes search results on context delete like we do for regular soup items. also fixes how optimistic updates happen by using onerror so that it doesn't force a full re-fetch where the sort order gets all out of whack and looks unstable (especially during serach)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
