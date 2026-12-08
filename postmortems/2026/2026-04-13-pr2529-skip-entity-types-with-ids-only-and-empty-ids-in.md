---
pr: 2529
title: "fix(search): skip entity types with ids_only and empty IDs in unified search"
date: 2026-04-13
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
severity: user-facing
source: enriched
---

# fix(search): skip entity types with ids_only and empty IDs in unified search

[#2529](https://github.com/macro-inc/macro/pull/2529), merged 2026-04-13.

## Symptom

Unified search could return an unable-to-search error when a filter resolved to zero matching IDs.

## Root cause

`perform_unified_search` added channels and IDs-only document or chat queries even when their ID lists were empty.

## Fix

`simple_unified.rs` skips empty channel ID lists and skips document and chat clauses when IDs-only mode resolves to no IDs. The other selected entity clauses can still run.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
