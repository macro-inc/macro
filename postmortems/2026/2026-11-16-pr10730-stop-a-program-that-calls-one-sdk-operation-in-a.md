---
pr: 10730
title: "fix(code-mode): stop a program that calls one SDK operation in a loop"
date: 2026-11-16
area: "code-mode"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "code_execution"
  - "sdk"
paths:
  - "crates/agent_code_mode/src/inbound/toolset/shared/entities.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain/models.rs"
  - "crates/code_execution/src/domain/service/test.rs"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "packages/sdk/src/entities/email/message.ts"
  - "packages/sdk/src/entities/email/namespace.test.ts"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(code-mode): stop a program that calls one SDK operation in a loop

[#10730](https://github.com/macro-inc/macro/pull/10730), merged 2026-11-16.

## Symptom

An agent program repeatedly looked up the same operation until it ended with only Execution timed out.

## Root cause

Code execution lacked a per-operation limit and did not expose the repeated operation when a run reached its deadline.

## Fix

The sandbox counts SDK calls per operation and stops excessive repetition with an error naming the operation. It also reports a repeated operation near the deadline, and the SDK reuses recent thread reads for attachment lookup.

## How it was found

Production traces showed more than 128 calls to the same email thread operation.

## Prevention

`code_execution/src/domain/service/test.rs` and `src/outbound/deno/test.rs` cover the new operation limits and sandbox behavior.

## Prior art

None found.
