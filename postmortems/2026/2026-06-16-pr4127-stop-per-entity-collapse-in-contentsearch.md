---
pr: 4127
title: "fix(ai): stop per-entity collapse in ContentSearch/NameSearch"
date: 2026-06-16
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/search/search_service/content.rs"
  - "rust/cloud-storage/ai_tools/src/search/search_service/name.rs"
severity: user-facing
source: backfilled
---

# fix(ai): stop per-entity collapse in ContentSearch/NameSearch

[#4127](https://github.com/macro-inc/macro/pull/4127), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ContentSearch`/`NameSearch` passed `collapse: Some(true)`, which collapses results on the OpenSearch `entity_id` field — for channels that key is the channel id and for emails the thread id, so the AI tools returned only one message per channel/thread. Set to `None` so they return every matching message; documents/chats/call records are unaffected since the parent-child join already returns one parent per entity, making the collapse redundant there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
