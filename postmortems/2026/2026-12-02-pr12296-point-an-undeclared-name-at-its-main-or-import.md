---
pr: 12296
title: "fix(code-execution): point an undeclared name at its main or import"
date: 2026-12-02
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain.rs"
  - "crates/code_execution/src/domain/operations.rs"
  - "crates/code_execution/src/domain/operations/test.rs"
  - "crates/code_execution/src/domain/service.rs"
  - "crates/code_execution/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(code-execution): point an undeclared name at its main or import

[#12296](https://github.com/macro-inc/macro/pull/12296), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A program written as a script, with no `main`, fails the type check with `TS2304 [ERROR]: Cannot find name 'macro'.` and nothing more. The model often guesses again. On the read replica, over 7 days, that diagnostic came back 129 times in 34 sessions, and `Cannot find name 'execution'` 9 times in 9 more. A program that names an SDK type it never imported (`const channels: Channel[] = []`) gets the same bare error.

## Fix

- A TS2304 for a `CodeContext` field is followed by the `main` signature that takes it:
  `` `macro` is a field of main's argument: export async function main({ macro }: CodeContext) { ... }``
  The hint takes the run's `ContextShape`. A `session` or `execution` field in a run that isn't passed one says so, instead of advising a signature that would fail next.
- A TS2304 for a name the SDK root exports is followed by its import: `import type` for a type-only export (`Channel comes from the SDK: import type { Channel } from '@macro-inc/sdk';`), a plain `import` for a value or class (`Macro`, `msg`, error classes used with `instanceof`).
- `sdk_root_export` reads the root's export lists and its own declared classes, interfaces and types from the bundled `src/macro.d.ts`, and records which are type-only. Other names get no hint.
- The README's type-error section documents it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
