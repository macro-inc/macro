---
pr: 11779
title: "fix(code-execution): report a promise rejection nothing handled yet"
date: 2026-11-26
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: enriched
---

# fix(code-execution): report a promise rejection nothing handled yet

[#11779](https://github.com/macro-inc/macro/pull/11779), merged 2026-11-26.

## Symptom

A code-mode program could end with only Deno exited without a result when a started promise rejected before the program awaited it.

## Root cause

Deno terminated on the unhandled rejection before the bootstrap emitted a result frame.

## Fix

`crates/code_execution/src/outbound/deno/bootstrap.mjs` catches the unhandled rejection event and emits the rejection reason as the run error. The error also explains that already-started calls may have taken effect.

## How it was found

Production logs showed a failing host call followed by a Deno process exit without a frame.

## Prevention

`crates/code_execution/src/outbound/deno/test.rs` adds `reports_a_rejection_nothing_handled_yet` for the pinned runtime.

## Prior art

None found.
