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
source: backfilled
---

# fix(search): stop indexing canvas content

[#5028](https://github.com/macro-inc/macro/pull/5028), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Canvas documents now index via the existing parent-only path, so names remain searchable without emitting canvas content chunks. Removed the unused canvas parser and kept canvas delete-before-upsert behavior for reindex cleanup.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
