---
pr: 7710
title: "fix(documents): await sync-service init when finalizing markdown uploads"
date: 2026-10-07
area: "documents"
crates:
  - "document_storage_service"
  - "documents"
paths:
  - "crates/documents/src/inbound/toolset.rs"
  - "crates/documents/src/outbound/markdown_init.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(documents): await sync-service init when finalizing markdown uploads

[#7710](https://github.com/macro-inc/macro/pull/7710), merged 2026-10-07.

## Symptom

An uploaded Markdown file could be marked ready and then fail to open or return a snapshot.

## Root cause

In `markdown_init.rs`, the initializer spawned the snapshot write and returned before it completed. The upload finalizer runtime could suspend the task after the handler marked the document ready.

## Fix

Make `LexicalSyncMarkdownInitializer::new` await the write and return failures so the finalizer can retry. Preserve detached initialization for the long-lived document service and toolset, and stop retrying a snapshot-already-exists response.

## How it was found

Finalizer and sync-service logs showed a finalized upload with no initialization request, and opening that document returned sync errors.

## Prevention

Add awaited failure, conflict handling, and detached-return tests in `crates/documents/src/outbound/markdown_init.rs`.

## Prior art

None found.
