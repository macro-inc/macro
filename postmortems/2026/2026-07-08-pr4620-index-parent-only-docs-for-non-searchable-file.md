---
pr: 4620
title: "fix(search): index parent-only docs for non-searchable file types"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/document.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/document.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/document/test.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/raw_document.rs"
severity: user-facing
source: backfilled
---

# fix(search): index parent-only docs for non-searchable file types

[#4620](https://github.com/macro-inc/macro/pull/4620), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Files whose content isn't searchable (archives, audio/video, executables, fonts) previously got no doc at all in the `documents` index, making them invisible to server-side name search and tag/property filters; they now get a name-only parent doc (no chunks), which also unblocks `UpdateDocumentProperties` partial updates that used to no-op on 404. Images had the same gap — nothing indexed them anywhere — so the image early-return in the extract-text consumer is removed and they deliberately go through the same parent-only path. Existing files need a `POST /internal/backfill/documents` re-run (dev after merge, prod after release) to backfill their parents.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
