---
pr: 2529
title: "fix(search): skip entity types with ids_only and empty IDs in unified search"
date: 2026-04-13
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
severity: user-facing
source: backfilled
---

# fix(search): skip entity types with ids_only and empty IDs in unified search

[#2529](https://github.com/macro-inc/macro/pull/2529), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes "unable to search" error in unified search when entity types using ids_only mode resolve to zero matching IDs
- **Channels** (always ids_only: true): excluded from OpenSearch query when user has no channels
- **Documents/Chats** (ids_only when filtered by project, owner, file type): excluded when filters match nothing
- Emails and Projects are unaffected (emails never use ids_only, projects are not in OpenSearch)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
