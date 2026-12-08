---
pr: 3749
title: "fix: add env var to dss"
date: 2026-06-03
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/config.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix: add env var to dss

[#3749](https://github.com/macro-inc/macro/pull/3749), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

Document Storage Service loaded the task-embedding credential through separate local and deployed paths, including a runtime secret lookup.

## Fix

In `document_storage_service/src/config.rs`, `OpenaiApiKey` becomes required. In `main.rs`, the service reads it from the injected configuration while retaining the empty-value startup guard.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3735](https://github.com/macro-inc/macro/pull/3735): Introduced the task deduplication embedder that consumes this setting.
