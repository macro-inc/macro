---
pr: 5717
title: "fix: safer optimistic task creation (backend-first)"
date: 2026-08-18
area: "repo"
crates:
  - "documents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-email/util/decodeBase64.ts"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/util/taskComposerProperties.ts"
  - "apps/web/src/features/channel/Input/TaskComposer.tsx"
  - "apps/web/src/lib/core/util/base64.test.ts"
  - "apps/web/src/lib/core/util/base64.ts"
  - "apps/web/src/lib/core/util/create.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createTaskHandler200.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createTaskResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/bin/backfill_markdown_content_location.rs"
  - "crates/documents/src/domain/create/mod.rs"
  - "crates/documents/src/domain/markdown_backfill.rs"
  - "crates/documents/src/domain/models.rs"
  - "crates/documents/src/domain/ports/markdown.rs"
  - "crates/documents/src/domain/upload_finalize.rs"
  - "crates/documents/src/inbound/axum_router/create_task.rs"
  - "crates/documents/src/outbound/markdown_init.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix: safer optimistic task creation (backend-first)

[#5717](https://github.com/macro-inc/macro/pull/5717), merged 2026-08-18.

## Symptom

_not recorded_

## Root cause

`ComposeTask.tsx` generated a client-side Loro snapshot separately from the snapshot used to initialize the new task on the backend.

## Fix

The task creation response carries the backend's initial snapshot. `createTaskWithInitialSnapshot` decodes it, and `ComposeTask` uses that snapshot for its optimistic open instead of generating another one.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/base64.test.ts` adds coverage for the shared snapshot and email base64 decoder.

## Prior art

None found.
