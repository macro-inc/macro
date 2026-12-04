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
source: backfilled
---

# fix(search): highlight doc names on content-only hits

[#2742](https://github.com/macro-inc/macro/pull/2742), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Doc name search (Postgres `ILIKE` + `regexp_replace`) and content search (OpenSearch over `content`) run as separate paginated streams and are merged by \`updated_at\`. A doc whose name matches the query can arrive on a page only via its content hit — the PG name hit for that doc landed on a different cursor page — so its name renders unhighlighted in the sidebar.
- Synthesize a \`highlight.name\` in \`enrich_documents\` for any doc whose hits lack one but whose \`file_name\` contains the search term (case-insensitive). Threaded via \`Option<&str>\` from the unified handler, only passed when \`search_on\` is \`Name\` or \`NameContent\`.
- Helper lives in the \`name_search\` crate next to \`escape_regex\` so the in-memory and SQL paths share escaping semantics; regex dep added there, no new dep in \`search_service\`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
