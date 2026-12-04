---
pr: 12001
title: "fix(search): read curly double quotes as straight ones"
date: 2026-11-24
area: "search"
crates:
  - "search_service"
  - "web"
paths:
  - "apps/web/src/features/soup/search/create-search-state.test.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "apps/web/src/lib/queries/soup/search-quotes.ts"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/api/search/terms/test.rs"
severity: user-facing
source: enriched
---

# fix(search): read curly double quotes as straight ones

[#12001](https://github.com/macro-inc/macro/pull/12001), merged 2026-11-24.

## Symptom

Searches using curly quotes could miss email phrases or return items matching the words independently.

## Root cause

`split_search_terms` in `terms.rs` recognized only straight quote delimiters, and the web empty-query and exact-search checks did the same.

## Fix

The service normalizes curly double quotes before parsing terms and checking emptiness. The web app shares `straightenQuotes` between its query and search-state logic.

## How it was found

_not recorded_

## Prevention

`crates/search_service/src/api/search/terms/test.rs`, `email_operators/test.rs`, `apps/web/src/features/soup/search/create-search-state.test.ts`, and `apps/web/src/lib/queries/soup/search.test.tsx` cover curly-quoted input.

## Prior art

None found.
