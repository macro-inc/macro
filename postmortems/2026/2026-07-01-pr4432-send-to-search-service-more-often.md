---
pr: 4432
title: "fix(sync service): send to search service more often"
date: 2026-07-01
area: "sync service"
crates: []
paths:
  - "rust/sync-service/src/durable_object.rs"
severity: user-facing
source: enriched
---

# fix(sync service): send to search service more often

[#4432](https://github.com/macro-inc/macro/pull/4432), merged 2026-07-01.

## Symptom

A newly created document, such as an unopened task, could be absent from search.

## Root cause

The sync durable object reported changes when the last collaborator disconnected. A document with no connections never reached that path.

## Fix

`durable_object.rs` extracts `report_new_doc_state` and invokes it beyond the disconnect path, including at creation. It publishes the shallow snapshot to document storage and requests a search index update when search is enabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
