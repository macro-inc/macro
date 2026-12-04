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
source: backfilled
---

# fix(search): read curly double quotes as straight ones

[#12001](https://github.com/macro-inc/macro/pull/12001), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

Phones and Macs turn straight quotes into curly ones while you type (`“team lunch”`, or `„team lunch“` with a German keyboard). The search service split a query on straight quotes only, so a phrase typed in curly ones became separate words carrying the quote marks. Email matched none of them, because its word prefix is not analyzed (`“team*` looks for a token no mail holds). The other kinds did not miss: they analyze the term, so they found items holding the two words anywhere instead of the phrase. An operator's phrase (`subject:“team lunch”`) missed the same way.

## Fix

- **Search service** (`terms.rs`): `split_search_terms` and the empty-query check read `“`, `”` and `„` as `"`. Every phrase goes through those two, so Mail's field, the HTTP API, the SDK, the AI tools and every other kind of item read curly quotes alike, as do typed operators and a minus before a phrase.
- **Web app:** it reads a query's quotes in two places of its own, and both now straighten them first. It skips a search of nothing but quotes, which the service now answers 400 for curly ones as it does for straight ones, and it asks for exact matching when the whole text is one quoted phrase.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/soup/search/create-search-state.test.ts`
- `apps/web/src/lib/queries/soup/search.test.tsx`

## Prior art

_not recorded_
