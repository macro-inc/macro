---
pr: 1261
title: "fix(code-execution): record a program running out of memory as its outcome, not a warning"
date: 2026-12-12
area: "code-execution"
crates:
  - "code_execution"
  - "agent_harness_service"
paths:
  - "crates/ai/code_mode/code_execution/core/src/models.rs"
  - "crates/ai/code_mode/code_execution/core/src/service.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/exit.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/exit/test.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/test.rs"
  - "services/agent_harness_service/src/routine_code.rs"
  - "services/agent_harness_service/src/routine_code/test.rs"
  - "postmortems/2026/2026-12-12-pr1261-record-a-program-running-out-of-memory-as-its-outcome-not-a-warning.md"
severity: internal
source: written
---

# fix(code-execution): record a program running out of memory as its outcome, not a warning

[#1261](https://github.com/macro-inc/macro-internal/pull/1261).

## Symptom

About 700 "Deno child ended abnormally" warnings a day in production, signal 5
(V8 aborting at its heap limit), nearly all from one scheduled routine whose
code step runs out of memory on every run. The failures were not countable per
outcome, and the owner's run history did not say the step would keep failing.

## Root cause

The process span warned on every child that ended without a result, including
one V8 stopped at the heap limit, though the run's outcome already classified
that as a `Limit` failure. The failure carried no typed reason, so the routine
layer could only record "failed".

## Fix

`ExecutionFailure` carries `exceeded: Some(ExceededLimit::Memory { heap_mib })`
for a heap-limit death; the process span records `process.out_of_memory`
without a warning. A routine code step records `outcome = "out_of_memory"` and
`heap_mib`, logs it once at info, and tells the owner the limit and that it
fails every run until its code holds less.

## How it was found

Production logs and a sampled trace of the routine's code step (signal 5,
never answered). Our SDK pagination and helpers were checked for whole-list
buffering and yield page by page, so the memory is the program's own.

## Prevention

Unit tests for the span (no warning on a heap-limit death, a warning still for
other abnormal exits) and for the routine step's message and span outcome.

## Prior art

- [#12751](https://github.com/macro-inc/macro/pull/12751) (`2026-12-02-pr12751-say-when-a-program-runs-out-of-memory.md`):
  classified the heap-limit SIGTRAP as a `Limit` failure with a message; this
  change types it and stops the per-run warning.
