---
pr: 4762
title: "fix: use proper separate worker retry machines"
date: 2026-07-13
area: "repo"
crates:
  - "ai-editing-worker"
  - "documents"
paths:
  - "crates/documents/src/outbound/editing_worker_client.rs"
  - "services/ai-editing-worker/src/ai-editing/agents/supervisor.test.ts"
  - "services/ai-editing-worker/src/ai-editing/agents/supervisor.ts"
  - "services/ai-editing-worker/src/ai-editing/tools/dispatch.test.ts"
  - "services/ai-editing-worker/src/ai-editing/tools/dispatch.ts"
  - "services/ai-editing-worker/src/endpoints/edit.ts"
  - "services/ai-editing-worker/src/run-edit.ts"
severity: user-facing
source: enriched
---

# fix: use proper separate worker retry machines

[#4762](https://github.com/macro-inc/macro/pull/4762), merged 2026-07-13.

## Symptom

_not recorded_

## Root cause

The AI editing worker passed the same coding model instance into multiple child agents.

## Fix

Pass factories through `run-edit.ts`, the supervisor, and the tool dispatcher so each child can create a coding model when it starts. Simplify the worker model configuration supplied by `editing_worker_client.rs`.

## How it was found

_not recorded_

## Prevention

Update model injection in `services/ai-editing-worker/src/ai-editing/agents/supervisor.test.ts` and `tools/dispatch.test.ts`.

## Prior art

None found.
