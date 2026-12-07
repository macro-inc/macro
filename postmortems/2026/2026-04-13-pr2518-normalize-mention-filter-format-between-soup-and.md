---
pr: 2518
title: "fix(search): normalize mention filter format between soup and OpenSearch"
date: 2026-04-13
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "rust/cloud-storage/comms_db_client/src/messages/get_channel_message.rs"
  - "rust/cloud-storage/comms_db_client/src/model/mod.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/filter.rs"
severity: user-facing
source: enriched
---

# fix(search): normalize mention filter format between soup and OpenSearch

[#2518](https://github.com/macro-inc/macro/pull/2518), merged 2026-04-13.

## Symptom

Soup and search used different formats for the same mention filter value.

## Root cause

In `create-search-state.ts`, the frontend attached the index-specific prefix before building the Soup filter.

## Fix

Pass plain mention IDs from the frontend and add the user prefix in `rust/cloud-storage/search_service/src/api/search/simple/filter.rs`. Centralize the indexed representation in `SimpleMention`'s display implementation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
