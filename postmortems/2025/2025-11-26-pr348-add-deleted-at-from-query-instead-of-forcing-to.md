---
pr: 348
title: "fix(document_storage_service): add deleted_at from query instead of forcing to None"
date: 2025-11-26
area: "document_storage_service"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/src/history/mod.rs"
severity: user-facing
source: backfilled
---

# fix(document_storage_service): add deleted_at from query instead of forcing to None

[#348](https://github.com/macro-inc/macro/pull/348), merged 2025-11-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We used to filter out items with `"deletedAt" IS NOT NULL`. So we forced deletedAt to be None in the response objects. At some point that was removed so we need to expose the deletedAt value properly.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
