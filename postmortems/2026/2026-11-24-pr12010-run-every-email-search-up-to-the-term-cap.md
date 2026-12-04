---
pr: 12010
title: "fix(search): run every email search up to the term cap"
date: 2026-11-24
area: "search"
crates:
  - "opensearch_client"
  - "opensearch_query_builder"
  - "search_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/terms.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/opensearch_query_builder/src/query/match_bool_prefix.rs"
  - "crates/opensearch_query_builder/src/query/match_bool_prefix/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): run every email search up to the term cap

[#12010](https://github.com/macro-inc/macro/pull/12010), merged 2026-11-24.

## Symptom

Certain email searches below the 50-term cap failed with HTTP 500 or silently omitted mail from mixed search results.

## Root cause

The email query expanded terms into enough nested OpenSearch clauses to exceed the shard's limit, including analyzer splits for some ordinary terms.

## Fix

The email terms builder estimates clause cost and uses a compact representation above the budget. `search/emails/terms.rs` handles analyzed terms while keeping requests within the accepted term cap.

## How it was found

Local runs against the real OpenSearch indices reproduced the clause-limit rejection.

## Prevention

`opensearch_client/src/search/emails/test.rs` adds coverage for the revised term query.

## Prior art

- [#11999](https://github.com/macro-inc/macro/pull/11999): Added phrase prefix handling for hyphenated email terms.
