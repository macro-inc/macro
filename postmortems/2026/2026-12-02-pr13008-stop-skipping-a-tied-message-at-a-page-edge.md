---
pr: 13008
title: "fix(search): stop skipping a tied message at a page edge"
date: 2026-12-02
area: "search"
crates:
  - "models_search_cursor"
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/models_search_cursor/src/lib.rs"
  - "crates/models_search_cursor/src/test.rs"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/builder.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/channels/test.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/cursor_ties.rs"
  - "crates/opensearch_client/tests/content_search/main.rs"
  - "crates/search_service/src/api/search/crm_company.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): stop skipping a tied message at a page edge

[#13008](https://github.com/macro-inc/macro/pull/13008), merged 2026-12-02.

## Symptom

Search pagination could skip tied channel or email messages. With one hit per page, only one of five tied messages returned in each regression fixture.

## Root cause

The OpenSearch order and cursor used only timestamp and entity ID. Messages in one channel or thread could tie on both keys, and resuming passed over the remaining hits.

## Fix

The search builder adds message ID as the final sort key and the cursor carries the last hit ID. Channel search and unified content search use that tie-breaker when resuming.

## How it was found

The one-hit-per-page regression reproduced missing channel and email results on main.

## Prevention

`crates/opensearch_client/tests/content_search/cursor_ties.rs` covers tied pages, and `crates/models_search_cursor/src/test.rs` updates cursor coverage.

## Prior art

None found.
