---
pr: 11145
title: "fix(code-mode): expose lazy accessors and deadline guidance"
date: 2026-11-17
area: "code-mode"
crates:
  - "code-mode-sdk"
  - "code_execution"
  - "sdk"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/code_execution/src/outbound/deno/timers.mjs"
  - "packages/code-mode-sdk/AGENTS.md"
  - "packages/code-mode-sdk/scripts/typedoc.ts"
  - "packages/code-mode-sdk/src/documentation.test.ts"
  - "packages/sdk/src/entities/agent-sessions/agent-session.ts"
  - "packages/sdk/src/entities/agent-sessions/namespace.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/entities/crm/pipeline-entry.ts"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/src/entities/crm/pipelines.ts"
severity: user-facing
source: backfilled
---

# fix(code-mode): expose lazy accessors and deadline guidance

[#11145](https://github.com/macro-inc/macro/pull/11145), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Code-mode entity indexes reduced lazy accessors to bare field names, hiding that callers must invoke and await them. A `Promise.race` deadline guard received a sleep/poll error without guidance for parallel work.

The catalog regression failed on the missing `content(): Promise<string>` signature; the timer regression failed on the old sleep/poll diagnostic. Fresh generation now passes all 13 catalog checks, and the pinned-Deno runtime suite passes all 46 checks.

Before:

```text
Fields: channelId, content, createdAt, editedAt, entityType, id, mentions, updatedAt
Error: setTimeout is unavailable in ExecuteCode: do not sleep or poll in a program.
```

After:

```text
Fields: channelId, content(): Promise<string>, createdAt(): Promise<string>, editedAt(): Promise<string | undefined>, entityType, id, mentions, updatedAt(): Promise<string>
Custom timers are unsupported, including Promise.race deadline guards.
The host already enforces the execution deadline (30 s by default in ExecuteCode).
Use bounded batches with Promise.allSettled and return successful results with any failures before the deadline.
Promise.allSettled does not add a timeout.
```

## Fix

- Preserve lazy accessor call signatures and complete return types, including nullable values and generics, beside ordinary fields.
- Keep the 16 KiB per-index and 32 KiB result budgets. Shorten only long CRM and agent-session first sentences; keep their full explanations in the references.
- Explain timer deadline guards consistently for globals and imported timer modules, including supported batching and later checks through routines.
- Cover real Message/email/channel accessors, generic return types, all index sizes, and rejected deadline guards.
- Keep CRM CSV export limits and generic-pipeline restrictions in the index; align domain-blocking references with the backend's preserved record state.

Index sizes after adding signatures, before and after tightening source summaries:

| Index | Before tightening | Final | Spare under 16 KiB |
| --- | ---: | ---: | ---: |
| CRM | 16,782 B | 16,158 B | 226 B |
| agentSessions | 16,555 B | 16,252 B | 132 B |
| documents | 16,205 B | 16,205 B | 179 B |


Before/after terminal recording (canonical SDK Message reference and the pinned Deno bootstrap):



[Full-quality MP4](https://github.com/macro-inc/macro/blob/pr-assets/11145/proof.mp4)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/code-mode-sdk/src/documentation.test.ts`

## Prior art

_not recorded_
