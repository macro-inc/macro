---
pr: 5028
title: "fix(search): stop indexing canvas content"
date: 2026-07-20
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/parsers/canvas.rs"
  - "services/search_processing_service/src/parsers/mod.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: enriched
---

# fix(search): stop indexing canvas content

[#5028](https://github.com/macro-inc/macro/pull/5028), merged 2026-07-20.

## Symptom

Search indexed text chunks from Canvas documents.

## Root cause

Canvas used the raw-document content parser rather than a parent-only indexing path.

## Fix

`raw_document.rs` routes Canvas through `should_index_parent_only` so names remain searchable without content chunks. The patch removes the Canvas parser and retains the existing delete-before-upsert cleanup.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/process/document/raw_document/test.rs` adds coverage for the document upsert shape.

## Prior art

None found.
