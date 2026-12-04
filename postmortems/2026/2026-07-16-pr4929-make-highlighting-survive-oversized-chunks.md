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
source: backfilled
---

# fix(search): make highlighting survive oversized chunks, surface shard failures

[#4929](https://github.com/macro-inc/macro/pull/4929), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A single multi-megabyte chunk made the plain highlighter throw during the inner_hits fetch phase, which fails the entire shard and silently drops every hit on it from the HTTP 200 partial response. This sets OpenSearch's request-level `max_analyzer_offset` on all highlights so oversized fields get truncated highlights instead of failing the shard, logs `_shards` failures so partial results are visible, and caps indexed chunk content at 100k chars (only whole-file plaintext chunks ever exceed it).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
