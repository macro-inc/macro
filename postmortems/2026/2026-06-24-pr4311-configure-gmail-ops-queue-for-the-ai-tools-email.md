---
pr: 4311
title: "fix(email): configure gmail_ops_queue for the AI tools email service"
date: 2026-06-24
area: "email"
crates: []
paths:
  - "infra/packages/shared/src/ai_tools.ts"
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
severity: user-facing
source: enriched
---

# fix(email): configure gmail_ops_queue for the AI tools email service

[#4311](https://github.com/macro-inc/macro/pull/4311), merged 2026-06-24.

## Symptom

The AI email thread-label tool failed to enqueue changes with `gmail_ops_queue is not configured`.

## Root cause

`build_context.rs` built its SQS client without configuring the queue used by `UpdateThreadLabels`.

## Fix

The AI tool context reads `GMAIL_OPS_QUEUE` and configures the SQS client. `infra/packages/shared/src/ai_tools.ts` supplies the email service queue and grants send permission.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3728](https://github.com/macro-inc/macro/pull/3728): Addressed earlier agent tool environment wiring.
