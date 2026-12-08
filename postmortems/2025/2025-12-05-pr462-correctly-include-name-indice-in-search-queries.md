---
pr: 462
title: "fix(search_service): correctly include name indice in search queries"
date: 2025-12-05
area: "search_service"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/channels.rs"
  - "rust/cloud-storage/opensearch_client/src/search/chats.rs"
  - "rust/cloud-storage/opensearch_client/src/search/documents.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/unified.rs"
severity: user-facing
source: enriched
---

# fix(search_service): correctly include name indice in search queries

[#462](https://github.com/macro-inc/macro/pull/462), merged 2025-12-05.

## Symptom

Name search could omit matching channel, chat, document, and email names because the search request skipped the names index.

## Root cause

The entity-specific functions under `rust/cloud-storage/opensearch_client/src/search/` hardcoded their content indices. `search_unified` used the supplied indices without adding the names index for name-search modes.

## Fix

The channel, chat, document, and email searches choose the content index, the names index, or both from `args.search_on`. The unified search appends `SearchIndex::Names` when the mode includes names.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
