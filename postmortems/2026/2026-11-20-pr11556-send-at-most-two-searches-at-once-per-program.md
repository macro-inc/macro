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
source: backfilled
---

# fix(code-mode): send at most two searches at once per program

[#11556](https://github.com/macro-inc/macro/pull/11556), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A code-mode program that fans searches out with `Promise.all` sends them all to the search cluster at once. The cluster has few search threads per node, so every other user's search queues behind the burst. Over three days, the 10% of programs that ran five or more searches at once ran half of all agent searches. #11555 bounds each caller per server process, but a program reaches the bound on every replica, so it still sends 2 × replicas searches at once.

## Fix

- `packages/sdk/src/utils/concurrency.ts`, next to `mapConcurrently`: `callLimit(n)` runs at most `n` calls at once, the rest waiting in call order. `limitCalls(sdk, limit)` routes an SDK client's method calls through it.
- `setDefaultSearchLimit(n)` installs one limit for the whole process. When it is set, every `MacroClient` wraps its search service client in it, so `macro.search` and every entity's `search` share it.
- The code-mode bootstrap installs it (`limitSearches(2)`) before building the program's client, the way it installs its request gate and observer. A Deno process runs one program, so every client a program builds shares the two slots.
- The `macro.search` agent guide says code mode holds extra searches back, so fanning out gains little.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/code-mode-sdk/src/index.test.ts`
- `packages/sdk/src/utils/concurrency.test.ts`
- `packages/sdk/tests/search.test.ts`

## Prior art

_not recorded_
