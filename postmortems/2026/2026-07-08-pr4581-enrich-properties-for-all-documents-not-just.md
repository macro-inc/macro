---
pr: 4581
title: "fix(search): enrich properties for all documents, not just markdown"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
severity: user-facing
source: backfilled
---

# fix(search): enrich properties for all documents, not just markdown

[#4581](https://github.com/macro-inc/macro/pull/4581), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Document search enrichment only fetched properties for `file_type == "md"`, a leftover from before tags on non-markdown documents — so a tagged non-md file matched the server-side tag filter but came back without `properties`, and the client-side tag guard dropped the row from the results list.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
