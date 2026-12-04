---
pr: 11445
title: "fix(search): remove the chunks a document reindex did not rewrite"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/src/delete/document.rs"
  - "crates/opensearch_client/src/document.rs"
  - "crates/opensearch_client/src/error.rs"
  - "services/search_processing_service/Cargo.toml"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: enriched
---

# fix(search): remove the chunks a document reindex did not rewrite

[#11445](https://github.com/macro-inc/macro/pull/11445), merged 2026-11-19.

## Symptom

Search could return removed text from older document versions or pages missing from the latest PDF.

## Root cause

Reindexing upserted new chunks but could leave obsolete chunk IDs. Raw text and code had fresh IDs on each run.

## Fix

After a successful write, delete stale chunks for that document while keeping its parent and newly written chunks. Use a fixed node ID for the raw text or code chunk.

## How it was found

_not recorded_

## Prevention

Cover stable raw document chunk IDs in `services/search_processing_service/src/process/document/raw_document/test.rs`.

## Prior art

None found.
