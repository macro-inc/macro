---
pr: 13008
title: "fix(search): stop skipping a tied message at a page edge"
date: 2026-12-02
area: "search"
crates:
  - "models_search_cursor"
  - "opensearch_client"
  - "search_service"
paths:
  - "crates/models_search_cursor/src/lib.rs"
  - "crates/models_search_cursor/src/test.rs"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/search/builder.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/channels/test.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/search/unified/test.rs"
  - "crates/opensearch_client/tests/content_search/cursor_ties.rs"
  - "crates/opensearch_client/tests/content_search/main.rs"
  - "crates/search_service/src/api/search/crm_company.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): stop skipping a tied message at a page edge

[#13008](https://github.com/macro-inc/macro/pull/13008), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Unified content search and find in a channel (message order) page with OpenSearch `search_after` over `[sent_at or updated_at millis desc, entity_id asc]`, and their cursor carried only those two values from the last hit on the page. The channels index holds one document per message with the channel's `entity_id`, and the emails index one per message with the thread's. Two messages of one channel, or of one thread, in the same millisecond tie on both keys, so a page that ended between them resumed past the whole tie and the next one was never returned. Find in a channel is the most exposed: every hit there shares one `entity_id`. The new test shows it on main: with one hit per page, unified search returned 1 of 5 tied channel messages and 1 of 5 tied thread messages.

## Fix

```
sort:   [time desc, entity_id asc, message_id asc (unmapped: keyword, missing: _first)]
cursor: UpdatedAt { updated_at, entity_id, hit_id: last hit's message id, or none }
search_after: [millis, entity_id, hit_id or ""]
```

A hit without a `message_id` (a document, chat, call, agent session, project or event) is the only hit of its entity. It sorts first in the last key, before the `""` its cursor sends, so the next page starts after it. Every message id sorts after `""`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/tests/content_search/cursor_ties.rs`
- `crates/opensearch_client/tests/content_search/main.rs`

## Prior art

_not recorded_
