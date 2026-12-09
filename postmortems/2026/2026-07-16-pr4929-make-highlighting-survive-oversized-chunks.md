---
pr: 4929
title: "fix(search): make highlighting survive oversized chunks, surface shard failures"
date: 2026-07-16
area: "search"
crates:
  - "opensearch_client"
  - "opensearch_query_builder"
paths:
  - "crates/opensearch_client/src/search/call_records.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/chats.rs"
  - "crates/opensearch_client/src/search/documents.rs"
  - "crates/opensearch_client/src/search/documents/test.rs"
  - "crates/opensearch_client/src/search/mod.rs"
  - "crates/opensearch_client/src/search/model/mod.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/src/upsert/document.rs"
  - "crates/opensearch_client/src/upsert/document/test.rs"
  - "crates/opensearch_query_builder/src/request/highlight.rs"
severity: user-facing
source: enriched
---

# fix(search): make highlighting survive oversized chunks, surface shard failures

[#4929](https://github.com/macro-inc/macro/pull/4929), merged 2026-07-16.

## Symptom

Search returned HTTP 200 with missing hits when highlighting an oversized chunk failed during fetch.

## Root cause

OpenSearch's plain highlighter threw on a multi-megabyte field during `inner_hits`, dropping results from the affected shard.

## Fix

The search builders cap highlight analysis at 999,999 characters and log shard failures on partial responses. `upsert/document.rs` caps indexed chunk content at 100,000 characters.

## How it was found

_not recorded_

## Prevention

`opensearch_client/src/search/documents/test.rs` and `search/unified/test.rs` check the highlight limit, and `src/upsert/document/test.rs` checks chunk capping.

## Prior art

None found.
