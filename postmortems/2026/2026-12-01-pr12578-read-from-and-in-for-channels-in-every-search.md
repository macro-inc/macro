---
pr: 12578
title: "fix(search): read from: and in: for channels in every search"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "models_search"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/queries/mobile-full-text-search.ts"
  - "apps/web/src/features/email-view/search/email-search-operators.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/unified.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/email_operators.rs"
  - "crates/search_service/src/api/search/email_operators/test.rs"
  - "crates/search_service/src/api/search/email_operators/typed_operators.json"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/search.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: enriched
---

# fix(search): read from: and in: for channels in every search

[#12578](https://github.com/macro-inc/macro/pull/12578), merged 2026-12-01.

## Symptom

A unified search combining a sender and channel could miss matching messages, and a plain channel name after `in:` searched only mail.

## Root cause

Email parsing claimed the sender and location operators in mixed searches. When channel-only filters disabled email parsing, a sender could remain plain text.

## Fix

Resolve sender and location operators per searchable kind in the search service. Map the sender to channel messages, call speakers, and mail, and match unprefixed location names against channels and mail labels. Mirror the parser rules on the web.

## How it was found

_not recorded_

## Prevention

Add shared parser and filter cases in `search_operators/test.rs`, `simple/simple_unified/test.rs`, and the web `search-operators.test.ts`.

## Prior art

None found.
