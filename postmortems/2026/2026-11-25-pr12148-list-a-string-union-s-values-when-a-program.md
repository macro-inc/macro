---
pr: 12148
title: "fix(code-execution): list a string union's values when a program passes another"
date: 2026-11-25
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

# fix(code-execution): list a string union's values when a program passes another

[#12148](https://github.com/macro-inc/macro/pull/12148), merged 2026-11-25.

## Symptom

Type errors for an invalid SDK string value named the union alias without telling the caller which values it accepted.

## Root cause

The diagnostic enrichment in `code_execution/src/domain/service.rs` only added hints for missing members.

## Fix

Extract string literal alternatives from SDK declarations in `domain/operations.rs`. Append them to supported assignment and argument diagnostics when the target is an SDK string union.

## How it was found

Production execution diagnostics showed repeated invalid literals followed by repair attempts.

## Prevention

`code_execution/src/domain/operations/test.rs` and `domain/service/test.rs` cover union extraction and diagnostic hints.

## Prior art

None found.
