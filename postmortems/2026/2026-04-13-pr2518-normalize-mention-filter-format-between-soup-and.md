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
source: backfilled
---

# fix(search): normalize mention filter format between soup and OpenSearch

[#2518](https://github.com/macro-inc/macro/pull/2518), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Moved the `user:` prefix for mention IDs from the frontend (`create-search-state.ts`) to the Rust search service (`filter.rs`)
- The frontend now sends plain `MacroUserIdStr` values (e.g. `macro|user@example.com`), keeping the soup AST layer consistent
- The search service prepends `user:` right before building the OpenSearch query, where the prefixed format is actually needed

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
