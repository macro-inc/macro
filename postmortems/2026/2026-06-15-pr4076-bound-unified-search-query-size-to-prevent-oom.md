---
pr: 4076
title: "fix(search): bound unified_search query size to prevent OOM"
date: 2026-06-15
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/simple/mod.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): bound unified_search query size to prevent OOM

[#4076](https://github.com/macro-inc/macro/pull/4076), merged 2026-06-15.

## Symptom

Unified search could exhaust the service's memory while building a query.

## Root cause

The query builder in `simple_unified.rs` accepted an unbounded term list and duplicated term data across generated clauses, resulting in quadratic growth.

## Fix

Apply `enforce_term_limits` before constructing the OpenSearch queries. Reject requests over the term-count limit as a bad request and truncate overlong terms at character boundaries.

## How it was found

The PR body reports that the service was killed after exhausting memory while building a search request.

## Prevention

Add coverage for term limits in `search_service/src/api/search/simple/simple_unified/test.rs`.

## Prior art

None found.
