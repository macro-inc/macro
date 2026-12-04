---
pr: 11780
title: "fix(code-execution): let programs import CodeContext from the SDK"
date: 2026-11-26
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/domain/context.rs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: backfilled
---

# fix(code-execution): let programs import CodeContext from the SDK

[#11780](https://github.com/macro-inc/macro/pull/11780), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

`CodeContext`, the type of an attended program's `main` argument, is ambient: the checker declares it globally. Models import it like any other SDK type, with `import type { CodeContext } from '@macro-inc/sdk'`. The type check then rejects the program with TS2305 before it runs, which costs a repair turn. Over about 42 hours of code-mode runs, 26 of the 39 TS2305 rejections were this import, across 24 sessions.

## Fix

- The checker's per-run declarations (`program_context` in `crates/code_execution/src/domain/context.rs`) now augment `@macro-inc/sdk` with `export type CodeContext = globalThis.CodeContext`. That import now checks and names the same merged type, including `session` and `execution` when the run has them. Programs that don't import it are unchanged.
- Nothing changes at run time. The import is type-only, and a plain `import { CodeContext }` is elided by the transpiler.
- Routine steps are checked with `StepContext` from `routine_program` and are not affected.
- New real-Deno test `code_context_can_be_imported_from_the_sdk`. It runs both import forms, and checks that the imported type is still the real one: assigning `webAppUrl` to a `number` fails with TS2322. A session execution's run reads `sessionId`, `session`, `executionId` and `execution` through the imported type. Before the fix it fails with the same TS2305 that production shows (see Test evidence).
- `crates/code_execution/AGENTS.md` notes it.

`the_cpu_limit_stops_a_busy_program` fails on this machine with "Deno runner infrastructure failed", on `main` as well. It is a host limit and unrelated to this PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
