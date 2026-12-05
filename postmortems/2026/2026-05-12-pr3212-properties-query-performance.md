---
pr: 3212
title: "fix(soup): properties query performance"
date: 2026-05-12
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260511131825_properties_performance.sql"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
severity: user-facing
source: enriched
---

# fix(soup): properties query performance

[#3212](https://github.com/macro-inc/macro/pull/3212), merged 2026-05-12.

## Symptom

Soup queries spent extra database work on task property filtering and access checks.

## Root cause

The whole-column JSON GIN index did not support predicates on `values->'value'`. Dynamic SQL also built branches that could not match and materialized and deduplicated accessible items.

## Fix

Add partial expression GIN indexes for assignee and status plus a composite access index in `20260511131825_properties_performance.sql`. In `pg_soup_repo/expanded/dynamic.rs`, prune impossible branches, use semi-joins for access checks and order conditional document joins correctly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1366](https://github.com/macro-inc/macro/pull/1366): Earlier performance work on the same dynamic Soup query.
