---
pr: 2742
title: "fix(search): highlight doc names on content-only hits"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/name_search/Cargo.toml"
  - "rust/cloud-storage/name_search/src/lib.rs"
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
  - "rust/cloud-storage/search_service/src/api/search/document/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/enrich.rs"
  - "rust/cloud-storage/search_service/src/api/search/unified.rs"
severity: user-facing
source: enriched
---

# fix(search): highlight doc names on content-only hits

[#2742](https://github.com/macro-inc/macro/pull/2742), merged 2026-04-21.

## Symptom

A document's name could appear without highlighting in search even when it matched the query.

## Root cause

The name and content searches used independent cursors. A content hit could reach the current page while the matching Postgres name hit was on another page.

## Fix

`document.rs` fills in a name highlight for matching documents whose current hits lack one. The unified search passes the term for name-enabled modes, and `name_search/src/lib.rs` provides a case-insensitive highlighter that escapes regex metacharacters.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/name_search/src/lib.rs` adds highlighter tests including regex metacharacters. `rust/cloud-storage/search_service/src/api/search/document/test.rs` updates the result-construction tests for the optional term.

## Prior art

None found.
