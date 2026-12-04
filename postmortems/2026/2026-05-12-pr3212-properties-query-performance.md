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
source: backfilled
---

# fix(soup): properties query performance

[#3212](https://github.com/macro-inc/macro/pull/3212), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR lands a number of performance improvements for dynamic soup queries.

Most notably this includes avoiding doing full row scans on properties json objects and pruning nil branches

- **Add property filter performance indexes**
- **Prune impossible soup query branches**
- **Use semi-joins for soup access checks**
- **Fix conditional document join ordering**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
