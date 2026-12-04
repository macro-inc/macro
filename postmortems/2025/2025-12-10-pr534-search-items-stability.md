---
pr: 534
title: "fix: search items stability"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/search_service/Cargo.toml"
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/chat.rs"
  - "rust/cloud-storage/search_service/src/api/search/chat/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
  - "rust/cloud-storage/search_service/src/api/search/document/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/email.rs"
  - "rust/cloud-storage/search_service/src/api/search/email/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/project.rs"
severity: user-facing
source: enriched
---

# fix: search items stability

[#534](https://github.com/macro-inc/macro/pull/534), merged 2025-12-10.

## Symptom

Search callers could receive entities in a different order from the original hits, and repeated calls with the same hits could return different orders.

## Root cause

`construct_search_result` in the search service grouped hits by entity ID in a `HashMap` and built the response by iterating that map. Iteration did not preserve the order in which entities first appeared in the hits.

## Fix

The search result builders use `IndexMap` to group hits in insertion order. They emit each entity group in the order its first hit appeared.

## How it was found

_not recorded_

## Prevention

The added `test_sort_stability` tests in `rust/cloud-storage/search_service/src/api/search/channel/test.rs` and `rust/cloud-storage/search_service/src/api/search/chat/test.rs` exercise preservation of input order. The diff also adds coverage in `rust/cloud-storage/search_service/src/api/search/document/test.rs` and `rust/cloud-storage/search_service/src/api/search/email/test.rs`.

## Prior art

None found.
