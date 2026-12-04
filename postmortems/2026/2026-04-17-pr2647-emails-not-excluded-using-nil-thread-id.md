---
pr: 2647
title: "fix(search): emails not excluded using nil thread id"
date: 2026-04-17
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/query-filters.ts"
  - "rust/cloud-storage/models_search/src/unified.rs"
severity: user-facing
source: backfilled
---

# fix(search): emails not excluded using nil thread id

[#2647](https://github.com/macro-inc/macro/pull/2647), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This updates the search filter parsing to check `email_thread_ids` rather than `recipients` for nil uuid instead to make it consistent with the checks for the other entity types

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
