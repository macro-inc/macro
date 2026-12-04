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
source: backfilled
---

# fix(search): break created_at ties using message_id (uuidv7)

[#3097](https://github.com/macro-inc/macro/pull/3097), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel find-bar / search results that share a `created_at` second came back in non-deterministic order — `entity_id == channel_id` for every message in a channel, so the existing tiebreaker doesn't disambiguate them. Sort each channel's hits by `(created_at, message_id)` DESC after grouping (mirrors the `sequence_num` pattern in call_records). `message_id` is uuidv7, so DESC keeps newer messages first.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
