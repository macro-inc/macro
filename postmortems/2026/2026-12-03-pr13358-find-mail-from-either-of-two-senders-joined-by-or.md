---
pr: 13358
title: "fix(search): find mail from either of two senders joined by OR"
date: 2026-12-03
area: "search"
crates:
  - "docs"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operators.test.ts"
  - "apps/web/src/features/next-soup/core/search-operators.ts"
  - "crates/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/search_operators.rs"
  - "crates/search_service/src/api/search/search_operators/test.rs"
  - "crates/search_service/src/api/search/search_operators/typed_operators.json"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "docs/agent-guide/search.md"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: enriched
---

# fix(search): find mail from either of two senders joined by OR

[#13358](https://github.com/macro-inc/macro/pull/13358), merged 2026-12-03.

## Symptom

A Search From expression joining two senders with OR found no mail from either sender.

## Root cause

The unified parser excluded email for multiple From values. The mail parser could instead require both senders and keep OR as text.

## Fix

Represent the OR as one `MailFrom` sender group and match any of its addresses after resolving the caller's inboxes. Carry the group into email search for mixed and email-only searches.

## How it was found

_not recorded_

## Prevention

Cover sender groups in `search-operators.test.ts`, `crates/search_service/src/api/search/search_operators/test.rs`, and `crates/opensearch_client/tests/content_search/email_operators.rs`.

## Prior art

None found.
