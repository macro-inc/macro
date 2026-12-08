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
source: enriched
---

# fix(code-execution): let programs import CodeContext from the SDK

[#11780](https://github.com/macro-inc/macro/pull/11780), merged 2026-11-26.

## Symptom

Code-mode programs importing `CodeContext` from the SDK failed type checking with TS2305.

## Root cause

`program_context` declared `CodeContext` globally but did not export a module alias from `@macro-inc/sdk`.

## Fix

`crates/code_execution/src/domain/context.rs` augments the SDK module with an alias for `globalThis.CodeContext`. The type import retains the same per-run fields as the ambient declaration.

## How it was found

Telemetry showed that this import caused 26 of 39 TS2305 rejections over the sampled period.

## Prevention

`crates/code_execution/src/outbound/deno/test.rs` adds `code_context_can_be_imported_from_the_sdk` for both import forms and the resulting type.

## Prior art

None found.
