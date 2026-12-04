---
pr: 1736
title: "fix(ai): Rename variant to expected"
date: 2026-03-02
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/anthropic/src/types/response/code_execution.rs"
severity: user-facing
source: enriched
---

# fix(ai): Rename variant to expected

[#1736](https://github.com/macro-inc/macro/pull/1736), merged 2026-03-02.

## Symptom

An AI code execution error could fail to decode when the response used the expected invalid-input variant.

## Root cause

The Rust enum `CodeExecutionErrorCode` declared the error as `InvalidToolInput`.

## Fix

Rename the variant to `InvalidInput` in `anthropic/src/types/response/code_execution.rs`. The enum then uses the expected response variant.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
