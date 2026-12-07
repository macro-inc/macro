---
pr: 13316
title: "fix(search): leave out people named after -from:, -author: or -assignee:"
date: 2026-12-03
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
  - "apps/web/src/features/channel/Channel/channel-find-query.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-filters.ts"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "apps/web/src/features/universal-input/core/search.test.ts"
  - "apps/web/src/features/universal-input/core/search.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/unifiedSearchRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/models_search/src/unified.rs"
  - "crates/opensearch_client/src/search/calendar_events.rs"
  - "crates/opensearch_client/src/search/calendar_events/test.rs"
  - "crates/opensearch_client/src/search/call_records.rs"
  - "crates/opensearch_client/src/search/call_records/test.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/channels/test.rs"
  - "crates/opensearch_client/src/search/documents.rs"
  - "crates/opensearch_client/src/search/documents/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/calendar_organizers.rs"
  - "crates/opensearch_client/tests/content_search/channel_senders.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
severity: user-facing
source: enriched
---

# fix(search): leave out people named after -from:, -author: or -assignee:

[#13316](https://github.com/macro-inc/macro/pull/13316), merged 2026-12-03.

## Symptom

Searches using negated person operators could leave matching authors, senders or assignees in the result, or fail when no free text was present.

## Root cause

The parser treated the negative operator as a literal exclusion word, so it never built a person filter.

## Fix

Parse negative `from:`, `author:` and `assignee:` as person exclusions. Preserve the minus in completions and propagate excluded identities to the applicable backend source queries.

## How it was found

Development query comparisons showed the negative syntax did not remove the searcher's own items.

## Prevention

Update operator parsing, completion and request tests in the web search modules, and add exclusion coverage in `crates/search_service/src/api/search/search_operators/test.rs` and the OpenSearch source tests.

## Prior art

- [#13201](https://github.com/macro-inc/macro/pull/13201): Added the affirmative calendar organizer filter these negations extend.
