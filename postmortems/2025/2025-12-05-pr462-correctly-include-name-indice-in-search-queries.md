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
source: backfilled
---

# fix(search_service): correctly include name indice in search queries

[#462](https://github.com/macro-inc/macro/pull/462), merged 2025-12-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR correctly updates the indices we should use depending on the search_on argument.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
