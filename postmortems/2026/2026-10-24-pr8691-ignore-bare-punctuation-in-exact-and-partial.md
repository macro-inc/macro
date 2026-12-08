---
pr: 8691
title: "fix(search): ignore bare punctuation in exact and partial search terms"
date: 2026-10-24
area: "search"
crates:
  - "search_service"
paths:
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
severity: user-facing
source: enriched
---

# fix(search): ignore bare punctuation in exact and partial search terms

[#8691](https://github.com/macro-inc/macro/pull/8691), merged 2026-10-24.

## Symptom

Exact and partial searches returned no matches when the query included a standalone punctuation term.

## Root cause

The query builder ANDed one clause per whitespace-delimited term. A punctuation-only term yielded no tokens in OpenSearch and made its clause match nothing.

## Fix

Use `terms::drop_wordless_terms` before the term limit in unified and channel search. Keep punctuation for pattern modes and preserve punctuation-only queries as no-match searches.

## How it was found

The failure was reproduced against the calendar mapping in OpenSearch.

## Prevention

Add punctuation handling tests in `crates/search_service/src/api/search/terms/test.rs`.

## Prior art

None found.
