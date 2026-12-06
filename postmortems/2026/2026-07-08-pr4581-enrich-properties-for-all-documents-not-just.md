---
pr: 4581
title: "fix(search): enrich properties for all documents, not just markdown"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
severity: user-facing
source: enriched
---

# fix(search): enrich properties for all documents, not just markdown

[#4581](https://github.com/macro-inc/macro/pull/4581), merged 2026-07-08.

## Symptom

Tagged non-Markdown files could match the server tag filter and then disappear from search results.

## Root cause

`enrich_documents` in `search_service/src/api/search/document.rs` fetched properties only for Markdown. The client tag guard dropped other matches once they arrived without properties.

## Fix

The enrichment step builds entity references for every returned document. It fetches properties for those references so the client receives the matching tag on non-Markdown files.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
