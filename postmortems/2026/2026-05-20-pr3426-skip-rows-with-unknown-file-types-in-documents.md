---
pr: 3426
title: "fix(search): skip rows with unknown file types in documents backfill"
date: 2026-05-20
area: "search"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/src/document/get_documents_search.rs"
severity: user-facing
source: backfilled
---

# fix(search): skip rows with unknown file types in documents backfill

[#3426](https://github.com/macro-inc/macro/pull/3426), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The previous prod documents backfill ran for ~10 min, got through ~509k rows via the new keyset path, then aborted on a single row whose `fileType` value wasn't in the `FileType` enum because `try_map` propagated the per-row parse failure. Switches the source to `filter_map` + log a warning so one bad row can't stall the whole drain. Adding the missing variant itself will land in a separate PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
