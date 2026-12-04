---
pr: 11322
title: "fix(muppet): always put an error's message in its description"
date: 2026-11-18
area: "muppet"
crates:
  - "muppet"
paths:
  - "packages/muppet/core/error.ts"
  - "packages/muppet/core/test/error.test.ts"
severity: user-facing
source: enriched
---

# fix(muppet): always put an error's message in its description

[#11322](https://github.com/macro-inc/macro/pull/11322), merged 2026-11-18.

## Symptom

A starter-agent CI test sometimes reported a bare error name and stack frames without the empty-identity message.

## Root cause

`describeError` preferred `error.stack` without checking whether it included the name and message.

## Fix

In `packages/muppet/core/error.ts`, prepend the name and message if the stack lacks them. Return the name and message alone when there is no stack.

## How it was found

The empty identity regression flaked in CI.

## Prevention

Added absent-message, complete-stack, and no-stack cases in `packages/muppet/core/test/error.test.ts`.

## Prior art

None found.
