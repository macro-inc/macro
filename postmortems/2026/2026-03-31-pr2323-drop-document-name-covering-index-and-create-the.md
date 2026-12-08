---
pr: 2323
title: "fix(search): drop document name covering index and create the index without name"
date: 2026-03-31
area: "search"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20260331180000_document_name_search_covering_index.sql"
severity: user-facing
source: enriched
---

# fix(search): drop document name covering index and create the index without name

[#2323](https://github.com/macro-inc/macro/pull/2323), merged 2026-03-31.

## Symptom

The document name covering index hit a size limit.

## Root cause

The migration `20260331180000_document_name_search_covering_index.sql` included the document `name` in the index payload.

## Fix

The migration creates `idx_document_id_covering` with only `updatedAt` and `deletedAt` as included columns. Dropping the name from the payload reduces the size of indexed entries.

## How it was found

The PR body identifies a size limit during work on the migration.

## Prevention

No new regression test added.

## Prior art

None found.
