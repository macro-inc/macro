---
pr: 12793
title: "fix(email): read has:attachments, and say search doesn't reach Trash or Spam"
date: 2026-12-01
area: "email"
crates:
  - "docs"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/components/EmailEmptyState.test.tsx"
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.test.ts"
  - "apps/web/src/features/email-view/search/create-email-search-suggestions.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.test.ts"
  - "apps/web/src/features/email-view/search/email-search-scope.ts"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "docs/agent-guide/email.md"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: enriched
---

# fix(email): read has:attachments, and say search doesn't reach Trash or Spam

[#12793](https://github.com/macro-inc/macro/pull/12793), merged 2026-12-01.

## Symptom

Mail search failed to interpret plural `has:attachments`. Searching Trash or Spam showed a generic empty result despite those folders being outside the index.

## Root cause

The parser recognized only the singular attachment value and treated Trash and Spam as labels rather than unindexed views.

## Fix

Accept the plural in the web and service parsers. Recognize Trash and Spam as unsupported search scopes and offer to open the corresponding folder from `EmailEmptyState.tsx`.

## How it was found

_not recorded_

## Prevention

Update operator tests and fixtures under `search_service/src/api/search/` and add `EmailEmptyState.test.tsx` coverage.

## Prior art

- [#11940](https://github.com/macro-inc/macro/pull/11940): Introduced in-view mail search scoping with the `in:` operator.
