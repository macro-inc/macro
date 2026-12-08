---
pr: 13014
title: "fix(search): page through merged results without repeating or losing one"
date: 2026-12-02
area: "search"
crates:
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/tests/content_search/cursor_ties.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test/paging.rs"
severity: user-facing
source: enriched
---

# fix(search): page through merged results without repeating or losing one

[#13014](https://github.com/macro-inc/macro/pull/13014), merged 2026-12-02.

## Symptom

Paging through merged search results could repeat or skip hits or start over after a result without a timestamp.

## Root cause

The merge reordered time ties against source order, kept hits beyond the page cut, and fabricated cursor times for hits without one.

## Fix

Stable-sort the merged results by time and take a contiguous prefix in `simple_unified.rs`. Resume each source from that prefix and match cursor timestamps to the source sort, including email updated-time fallback and zero for absent times.

## How it was found

_not recorded_

## Prevention

`simple_unified/test/paging.rs` covers exact-once paging across the four sources, and `opensearch_client/tests/content_search/cursor_ties.rs` covers ties with missing email sent time.

## Prior art

- [#13008](https://github.com/macro-inc/macro/pull/13008): Added the message ID tie-break used by content paging.
