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
source: backfilled
---

# fix(search): leave items in the Trash out of search results

[#11688](https://github.com/macro-inc/macro/pull/11688), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Enrichment now drops a document, chat or project hit whose row has `deletedAt`, in the same `construct_search_result` step that already drops a hit whose row no longer exists (a purged document still in the index). That is the precedent followed: the server already hides non-live items at enrichment, and the Postgres chat name search already leaves out trashed chats. Every `/search` client reads enrichment, so the SDK, the API, the AI tools, skill search and routine drafting now get the results the web app already showed, from one place.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
