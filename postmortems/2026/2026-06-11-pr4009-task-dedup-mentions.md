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
source: backfilled
---

# fix: task dedup mentions

[#4009](https://github.com/macro-inc/macro/pull/4009), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add `markdownToEmbeddingText` to lexical-core, reducing mention/card/link tags to compact `[name](blockName:docId#channelMessageId)` text so embeddings are not dominated by mention JSON.
- Add an `embedding` target to lexical-service `/markdown/:docId`.
- Task composer similarity search converts the draft body client-side and sends embedding-format markdown directly to `/documents/similarity_search`.
- New-task duplicate detection fetches the created document as embedding-format markdown from lexical-service, falling back to the creation markdown.
- `lexical_client::get_markdown` now takes a `MarkdownTarget`; the task embeddings backfill fetches the `embedding` target.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/lexical-core/tests/mentions.test.ts`

## Prior art

_not recorded_
