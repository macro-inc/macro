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
source: enriched
---

# fix(code-execution): point an undeclared name at its main or import

[#12296](https://github.com/macro-inc/macro/pull/12296), merged 2026-12-02.

## Symptom

A code-mode program with an undeclared context field or SDK handle got a bare compiler diagnostic and no useful next step.

## Root cause

The type-check output did not identify fields provided by `CodeContext` or resolve undeclared names against SDK root exports.

## Fix

Add context-sensitive main signature hints and SDK import hints to the compiler diagnostic handling. Read SDK declarations through `sdk_root_export` to distinguish types from values.

## How it was found

Recorded code execution diagnostics contained repeated undeclared context names.

## Prevention

Add diagnostic and export lookup tests in `crates/code_execution/src/domain/service/test.rs` and `operations/test.rs`.

## Prior art

None found.
