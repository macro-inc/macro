---
pr: 3097
title: "fix(search): break created_at ties using message_id (uuidv7)"
date: 2026-05-06
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel/test.rs"
severity: user-facing
source: enriched
---

# fix(search): break created_at ties using message_id (uuidv7)

[#3097](https://github.com/macro-inc/macro/pull/3097), merged 2026-05-06.

## Symptom

Channel find-bar and search results with the same creation second could come back in an unstable order.

## Root cause

In `search_service/src/api/search/channel.rs`, hits in a channel shared the same entity ID, so the old tiebreaker could not distinguish messages with identical timestamps.

## Fix

After grouping, sort channel hits in `construct_search_result` by descending creation time and then descending UUIDv7 message ID. That gives same-second hits a deterministic order.

## How it was found

_not recorded_

## Prevention

Add `test_construct_search_result_breaks_created_at_ties_by_message_id` in `search_service/src/api/search/channel/test.rs`.

## Prior art

None found.
