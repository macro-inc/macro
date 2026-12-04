---
pr: 2141
title: "fix: use graphemes for counting item name lengths"
date: 2026-03-24
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/chat/Cargo.toml"
  - "rust/cloud-storage/chat/src/domain/service.rs"
  - "rust/cloud-storage/document_storage_service/Cargo.toml"
  - "rust/cloud-storage/document_storage_service/src/api/projects/create_project.rs"
  - "rust/cloud-storage/document_storage_service/src/api/projects/edit_project.rs"
  - "rust/cloud-storage/documents/Cargo.toml"
  - "rust/cloud-storage/documents/src/domain/service.rs"
  - "rust/cloud-storage/opensearch_client/Cargo.toml"
severity: user-facing
source: enriched
---

# fix: use graphemes for counting item name lengths

[#2141](https://github.com/macro-inc/macro/pull/2141), merged 2026-03-24.

## Symptom

Names could be rejected at the 100-character limit when they contained characters made up of multiple Unicode code points.

## Root cause

The chat, project, and document create and edit paths measured names with `chars().count()`, which counts Unicode scalar values.

## Fix

Use `graphemes(true).count()` in `chat/src/domain/service.rs`, the document storage project's create and edit handlers, and `documents/src/domain/service.rs`. Share the Unicode segmentation dependency across the workspace.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2109](https://github.com/macro-inc/macro/pull/2109): Addressed the item-name length limit in the same validation paths.
