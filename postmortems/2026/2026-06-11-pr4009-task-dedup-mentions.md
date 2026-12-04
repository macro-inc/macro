---
pr: 4009
title: "fix: task dedup mentions"
date: 2026-06-11
area: "repo"
crates: []
paths:
  - "js/app/packages/queries/storage/task-duplicates.ts"
  - "js/lexical-core/tests/mentions.test.ts"
  - "js/lexical-core/utils/mentions.ts"
  - "js/lexical-core/utils/parsers.ts"
  - "js/lexical-service/src/endpoints/markdown.ts"
  - "js/lexical-service/src/lib/convsersions.ts"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/documents/Cargo.toml"
  - "rust/cloud-storage/documents/src/inbound/axum_router.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router/create_task.rs"
  - "rust/cloud-storage/documents/src/inbound/axum_router/task_duplicates.rs"
  - "rust/cloud-storage/embedding/src/entity/task.rs"
  - "rust/cloud-storage/lexical_client/src/parse_markdown.rs"
  - "rust/cloud-storage/task_dedup/src/bin/backfill_task_embeddings.rs"
  - "rust/cloud-storage/task_dedup/src/domain/models.rs"
  - "rust/cloud-storage/task_dedup/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix: task dedup mentions

[#4009](https://github.com/macro-inc/macro/pull/4009), merged 2026-06-11.

## Symptom

Task similarity results could be dominated by serialized mention metadata from the task body.

## Root cause

The composer and backend embedding paths passed through Markdown with full mention JSON payloads.

## Fix

Add `markdownToEmbeddingText` and use it for composer-side similarity requests. Add the Lexical service embedding target and use it for new-task detection and the embeddings backfill, with the creation Markdown fallback for new tasks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3735](https://github.com/macro-inc/macro/pull/3735): Earlier change to the same task duplicate detection flow.
