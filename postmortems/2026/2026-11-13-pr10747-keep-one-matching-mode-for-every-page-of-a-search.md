---
pr: 10747
title: "fix(search): keep one matching mode for every page of a search"
date: 2026-11-13
area: "search"
crates:
  - "models_search_cursor"
  - "search_service"
paths:
  - "crates/models_search_cursor/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
severity: user-facing
source: enriched
---

# fix(search): keep one matching mode for every page of a search

[#10747](https://github.com/macro-inc/macro/pull/10747), merged 2026-11-13.

## Symptom

A paginated dynamic search returned only seven of twelve expected results in a dev walk.

## Root cause

Different storage processes could have different warm flag state. Later pages consulted the flag again and could switch from dynamic to strict matching mid-search.

## Fix

`SearchCursor` carries the document term-matching mode selected on the first page. `simple_unified.rs` reuses it on later pages for qualifying requests, with compatibility for older cursors.

## How it was found

A dev pagination walk stopped after a page was served in strict mode.

## Prevention

`crates/search_service/src/api/search/simple/simple_unified/test.rs` and `crates/search_service/src/api/search/terms/test.rs` update mode-selection coverage.

## Prior art

None found.
