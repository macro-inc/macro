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
source: enriched
---

# fix(search): emails not excluded using nil thread id

[#2647](https://github.com/macro-inc/macro/pull/2647), merged 2026-04-17.

## Symptom

Emails could still appear in search views that intended to exclude them.

## Root cause

The email exclusion sentinel was checked in `recipients`, while email threads have their own ID filter.

## Fix

`query-filters.ts` sends the exclusion sentinel in `email_thread_ids`. Search filter parsing checks that field consistently with the entity ID filters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2534](https://github.com/macro-inc/macro/pull/2534): Earlier search fix that excluded noise email results.
