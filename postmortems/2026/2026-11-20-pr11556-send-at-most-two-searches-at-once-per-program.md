---
pr: 11556
title: "fix(code-mode): send at most two searches at once per program"
date: 2026-11-20
area: "code-mode"
crates:
  - "code-mode-sdk"
  - "code_execution"
  - "sdk"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "packages/code-mode-sdk/src/index.test.ts"
  - "packages/code-mode-sdk/src/index.ts"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/search/namespace.ts"
  - "packages/sdk/src/utils/client.ts"
  - "packages/sdk/src/utils/concurrency.test.ts"
  - "packages/sdk/src/utils/concurrency.ts"
  - "packages/sdk/tests/search.test.ts"
severity: user-facing
source: enriched
---

# fix(code-mode): send at most two searches at once per program

[#11556](https://github.com/macro-inc/macro/pull/11556), merged 2026-11-20.

## Symptom

Concurrent searches from one agent program could queue other users' searches behind a burst.

## Root cause

The SDK dispatched parallel calls immediately, and the server limit applied separately on each replica.

## Fix

The Deno bootstrap installs a shared two-search limit for the program. SDK `callLimit` and `limitCalls` queue excess calls in arrival order across clients.

## How it was found

Search telemetry showed that programs with five or more concurrent searches accounted for half of agent searches over three days.

## Prevention

`packages/sdk/src/utils/concurrency.test.ts` and `packages/sdk/tests/search.test.ts` cover queued dispatch and the shared cap.

## Prior art

- [#11555](https://github.com/macro-inc/macro/pull/11555): introduced the per-process search limit.
