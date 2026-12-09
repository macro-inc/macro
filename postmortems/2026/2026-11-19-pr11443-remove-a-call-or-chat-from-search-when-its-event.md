---
pr: 11443
title: "fix(search): remove a call or chat from search when its event finds it gone"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process.rs"
  - "services/search_processing_service/src/process/call.rs"
  - "services/search_processing_service/src/process/call/test.rs"
  - "services/search_processing_service/src/process/chat.rs"
  - "services/search_processing_service/src/process/chat/test.rs"
  - "services/search_processing_service/src/process/test_support.rs"
severity: user-facing
source: enriched
---

# fix(search): remove a call or chat from search when its event finds it gone

[#11443](https://github.com/macro-inc/macro/pull/11443), merged 2026-11-19.

## Symptom

A removed call or chat could remain searchable when an indexing event arrived after its
source row was gone.

## Root cause

The call and chat indexing handlers returned success for missing source rows without
deleting the corresponding search documents.

## Fix

`services/search_processing_service/src/process/call.rs` deletes the missing call from
search. `chat.rs` removes a missing message and checks whether the whole chat is gone
before deleting its other entries.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/process/call/test.rs` and `chat/test.rs` assert
deletion requests for missing call and chat data.

## Prior art

None found.
