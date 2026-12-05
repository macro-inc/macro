---
pr: 12229
title: "fix(search): read a tag named by an emoji or holding quotes as typed"
date: 2026-11-25
area: "search"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.test.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/domain/operator_names.rs"
  - "crates/search_service/src/domain/operator_names/test.rs"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): read a tag named by an emoji or holding quotes as typed

[#12229](https://github.com/macro-inc/macro/pull/12229), merged 2026-11-25.

## Symptom

Typing or choosing an emoji-only tag or a tag name containing quotes could yield no
search results despite the tag existing.

## Root cause

The client and backend operator readers required a letter or digit. Quote stripping in
the input also disagreed with tag name lookup and suggestion output.

## Fix

`crates/search_service/src/api/search/search_operators.rs` and the web operator reader
accept non-ASCII tag names. `crates/search_service/src/domain/operator_names.rs` and the
frontend name and completion paths resolve quoted labels by their typed form.

## How it was found

_not recorded_

## Prevention

`crates/search_service/src/api/search/search_operators/typed_operators.json` pins shared
operator parsing. `crates/search_service/src/domain/operator_names/test.rs` and the web
search operator, completion, and lookup tests cover matching.

## Prior art

None found.
