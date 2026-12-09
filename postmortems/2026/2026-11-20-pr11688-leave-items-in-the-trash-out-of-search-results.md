---
pr: 11688
title: "fix(search): leave items in the Trash out of search results"
date: 2026-11-20
area: "search"
crates:
  - "search_freshness_probe"
  - "search_service"
paths:
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/chat.rs"
  - "crates/search_service/src/api/search/chat/test.rs"
  - "crates/search_service/src/api/search/document.rs"
  - "crates/search_service/src/api/search/document/test.rs"
  - "crates/search_service/src/api/search/project.rs"
  - "crates/search_service/src/api/search/project/test.rs"
  - "services/search_freshness_probe/AGENTS.md"
  - "services/search_freshness_probe/src/domain/ports.rs"
  - "services/search_freshness_probe/src/outbound/entities.rs"
severity: user-facing
source: enriched
---

# fix(search): leave items in the Trash out of search results

[#11688](https://github.com/macro-inc/macro/pull/11688), merged 2026-11-20.

## Symptom

API, SDK, and agent search results could include an owner's items still in Trash.

## Root cause

Search enrichment attached a deletion timestamp but relied on the web client to hide the result.

## Fix

The chat, document, and project search constructors discard entries whose database metadata has `deleted_at`. Enriched search results now enforce the Trash rule at the service.

## How it was found

_not recorded_

## Prevention

`search_service/src/api/search/chat/test.rs`, `document/test.rs`, and `project/test.rs` cover excluding deleted records.

## Prior art

None found.
