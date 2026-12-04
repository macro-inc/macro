---
pr: 4550
title: "fix: add database for traces"
date: 2026-07-08
area: "repo"
crates: []
paths:
  - ".github/workflows/deploy_ai_editing_worker.yml"
  - "docker-compose.yml"
  - "js/ai-editing-worker/Dockerfile"
  - "js/ai-editing-worker/migrations/0001_create_edit_traces.sql"
  - "js/ai-editing-worker/migrations/0002_trace_json.sql"
  - "js/ai-editing-worker/package.json"
  - "js/ai-editing-worker/scripts/edit.ts"
  - "js/ai-editing-worker/scripts/traces.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/coder-prompt.test.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/coder-prompt.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/coder.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/index.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/interpreter.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/model-options.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/snippet.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/supervisor.ts"
  - "js/ai-editing-worker/src/ai-editing/agents/types.ts"
  - "js/ai-editing-worker/src/ai-editing/awareness/awareness-source.ts"
  - "js/ai-editing-worker/src/ai-editing/prompts/SNIPPET.md"
  - "js/ai-editing-worker/src/ai-editing/prompts/SUPERVISOR.md"
  - "js/ai-editing-worker/src/ai-editing/queue/types.ts"
  - "js/ai-editing-worker/src/ai-editing/runtime.test.ts"
  - "js/ai-editing-worker/src/ai-editing/runtime.ts"
  - "js/ai-editing-worker/src/ai-editing/tools/dispatch.test.ts"
  - "js/ai-editing-worker/src/ai-editing/tools/dispatch.ts"
  - "js/ai-editing-worker/src/ai-editing/tools/index.ts"
  - "js/ai-editing-worker/src/ai-editing/tools/run-code.ts"
  - "js/ai-editing-worker/src/ai-editing/tools/snippets.ts"
  - "js/ai-editing-worker/src/endpoints/edit.ts"
  - "js/ai-editing-worker/src/endpoints/index.ts"
  - "js/ai-editing-worker/src/endpoints/traces.ts"
  - "js/ai-editing-worker/src/env.ts"
  - "js/ai-editing-worker/src/run-edit.ts"
  - "js/ai-editing-worker/src/trace-log.ts"
  - "js/ai-editing-worker/src/traces-db.ts"
  - "js/ai-editing-worker/wrangler.toml"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/document_storage_service/src/service/delete_document_worker/handle.rs"
  - "rust/cloud-storage/document_storage_service/src/service/delete_document_worker/mod.rs"
  - "rust/cloud-storage/documents/src/domain/ports/editing.rs"
  - "rust/cloud-storage/documents/src/outbound/editing_worker_client.rs"
  - "rust/cloud-storage/tools/xtask/crates/xtask_workflows/src/workflows/deploy_ai_editing_worker.rs"
  - "rust/cloud-storage/tools/xtask/crates/xtask_workflows/src/workflows/mod.rs"
  - "rust/cloud-storage/tools/xtask/crates/xtask_workflows/src/workflows/vars.rs"
severity: user-facing
source: enriched
---

# fix: add database for traces

[#4550](https://github.com/macro-inc/macro/pull/4550), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ai-editing-worker/migrations/` adds a D1 table for editing traces and changes its payload column to structured JSON. The worker tooling adds a trace reader, and Compose lets the local trace database persist on the host.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
