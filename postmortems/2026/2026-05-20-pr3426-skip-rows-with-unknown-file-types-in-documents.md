---
pr: 3426
title: "fix(search): skip rows with unknown file types in documents backfill"
date: 2026-05-20
area: "search"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/src/document/get_documents_search.rs"
severity: user-facing
source: enriched
---

# fix(search): skip rows with unknown file types in documents backfill

[#3426](https://github.com/macro-inc/macro/pull/3426), merged 2026-05-20.

## Symptom

The documents search backfill aborted after processing about 509,000 rows when it encountered an unknown file type.

## Root cause

In `rust/cloud-storage/macro_db_client/src/document/get_documents_search.rs`, `get_documents_for_search` used `try_map` and propagated a single unrecognized file type as a column decode error.

## Fix

Filter mapped rows, log a warning when the type cannot be parsed, and continue with valid documents. One unknown extension no longer aborts the batch.

## How it was found

The PR body records the failed keyset backfill run and the file-type parse failure.

## Prevention

No new regression test added.

## Prior art

- [#3412](https://github.com/macro-inc/macro/pull/3412): introduced the keyset path used by the failed run.
