---
pr: 12751
title: "fix(code-execution): say when a program runs out of memory"
date: 2026-12-02
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain/models.rs"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: backfilled
---

# fix(code-execution): say when a program runs out of memory

[#12751](https://github.com/macro-inc/macro/pull/12751), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

When a program fills its heap, V8 aborts the Deno child with SIGTRAP before the child can write a terminal frame. The run then says only `Deno exited without a result`. The model can't tell a memory cap from a crash, so it retries blind.

Production evidence (Datadog, last 7 days, all users): 16 `Deno child ended abnormally` warnings with `process.signal = 5`, every one with `answered = false`. One sampled case paged `workspace.page({ limit: 500 })` three times over GitHub pull-request items, then died at 304 MB peak RSS before it reached its next call.

## Fix

- `outbound/deno.rs`: a child that exits by SIGTRAP without a terminal frame now fails with `FailureCode::Limit`. The message names the heap cap and how to stay under it: smaller pages, fewer fields, one page at a time. The SIGXCPU check still runs first. A child that answered and then exited badly still reports `Deno exited unsuccessfully`.
- Test `a_program_that_fills_its_heap_is_told_it_ran_out_of_memory` runs a real Deno child.
- The README limits table and the `Limit` doc comment now cover this case.

V8 also uses SIGTRAP for its other fatal errors (failed `CHECK`s, invalid sizes). Those are rare and mostly memory-shaped, so they would get this message too.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
