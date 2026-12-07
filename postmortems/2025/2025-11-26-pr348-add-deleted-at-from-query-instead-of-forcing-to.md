---
pr: 348
title: "fix(document_storage_service): add deleted_at from query instead of forcing to None"
date: 2025-11-26
area: "document_storage_service"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/src/history/mod.rs"
severity: user-facing
source: enriched
---

# fix(document_storage_service): add deleted_at from query instead of forcing to None

[#348](https://github.com/macro-inc/macro/pull/348), merged 2025-11-26.

## Symptom

User history returned an empty deletion timestamp for items that had been deleted.

## Root cause

In `macro_db_client/src/history/mod.rs`, `get_user_history` hardcoded `None` in three result mappings after the query stopped excluding deleted items.

## Fix

Use each row's `deleted_at` in all three mappings. The history response now carries the deletion state returned by the query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
