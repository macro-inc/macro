---
pr: 12015
title: "fix(sdk): let programs import entity handle types from the root"
date: 2026-11-26
area: "sdk"
crates:
  - "code_execution"
  - "sdk"
paths:
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/tests/root-exports.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): let programs import entity handle types from the root

[#12015](https://github.com/macro-inc/macro/pull/12015), merged 2026-11-26.

## Symptom

Code-mode programs could fail type checking when importing entity handles from the SDK root.

## Root cause

Several SDK handle classes were absent from the root exports in `packages/sdk/src/macro.ts`.

## Fix

Export entity handles as types from the root. Make typed program helpers resolve their actual class definitions.

## How it was found

Production type-check telemetry recorded repeated missing export errors for entity handles.

## Prevention

Add SDK export completeness coverage in `packages/sdk/tests/root-exports.test.ts` and Deno import and type-check coverage in `crates/code_execution/src/outbound/deno/test.rs`.

## Prior art

None found.
