---
pr: 12336
title: "fix(email): find a tag named by an emoji or holding quotes with label:"
date: 2026-11-27
area: "email"
crates:
  - "docs"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/view-shell/search-terms.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.test.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/soup-view/search-operator-lookup.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/terms.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): find a tag named by an emoji or holding quotes with label:

[#12336](https://github.com/macro-inc/macro/pull/12336), merged 2026-11-27.

## Symptom

Mail search could not filter by a tag named with only emoji or by a tag whose name contained quote marks.

## Root cause

Mail label parsing required a letter or digit, and exact name comparison retained quotation marks that the query parser stripped.

## Fix

The email search service treats non-ASCII label values as valid and normalizes phrase quotes for comparison. The Mail operator parsing and suggestions apply the same rules.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/search/email-search-operators.test.ts`, `create-email-search-suggestions.test.ts`, and `crates/search_service/src/domain/email_search/test.rs` cover operator parsing, suggestions, and matching.

## Prior art

- [#12229](https://github.com/macro-inc/macro/pull/12229): Addressed the same name forms for the general Search tag operator.
