---
pr: 11445
title: "fix(search): remove the chunks a document reindex did not rewrite"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/src/delete/document.rs"
  - "crates/opensearch_client/src/document.rs"
  - "crates/opensearch_client/src/error.rs"
  - "services/search_processing_service/Cargo.toml"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): remove the chunks a document reindex did not rewrite

[#11445](https://github.com/macro-inc/macro/pull/11445), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A reindex only ever added or overwrote chunks. Text and code files got a new chunk id on every reindex, so each version's chunk stayed beside the next, and a PDF reindexed with fewer pages (a DOCX's converted PDF overwritten in place, for example) kept the pages it no longer had. Search matched text the document no longer contained.

## Fix

- `upsert_document`: after the write succeeds, the document's chunks other than the parent and the ones just written are deleted, for every file type (`OpensearchClient::delete_stale_document_chunks`, one delete-by-query on the document's `entity_id` with the written ids excluded).
- Markdown, canvas and design files deleted every chunk before writing; they now get the same cleanup after the write, so a reindex no longer leaves the document absent from search while it runs, and an emptied document keeps its parent (name search) instead of disappearing.
- A text or code file indexes as one chunk with the fixed node id `0`, like Photoshop and Illustrator files, so a new version overwrites it and two reindexes running at once (a live event and a backfill or replay on the queue) keep each other's chunk instead of deleting it.
- Document deletes now fail when OpenSearch answers 2xx with per-document failures or a timeout, rather than reading a partial delete as done.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
