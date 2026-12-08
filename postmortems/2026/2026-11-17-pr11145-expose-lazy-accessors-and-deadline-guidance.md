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
source: enriched
---

# fix(code-mode): expose lazy accessors and deadline guidance

[#11145](https://github.com/macro-inc/macro/pull/11145), merged 2026-11-17.

## Symptom

The code-mode catalog made asynchronous entity accessors look like fields. A custom deadline guard returned a generic timer error.

## Root cause

The catalog formatter printed field names without accessor signatures, and the Deno bootstrap's timer diagnostic only discussed sleeping and polling.

## Fix

The catalog prints accessor signatures and promise return types. `bootstrap.mjs` explains the host deadline and how bounded batches can return partial results.

## How it was found

Catalog and timer regressions failed against the previous behavior.

## Prevention

`packages/code-mode-sdk/src/documentation.test.ts` checks accessor signatures, and `crates/code_execution/src/outbound/deno/test.rs` checks timer guidance.

## Prior art

None found.
