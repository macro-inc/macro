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
source: backfilled
---

# fix(email): configure gmail_ops_queue for the AI tools email service

[#4311](https://github.com/macro-inc/macro/pull/4311), merged 2026-06-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`UpdateThreadLabels` enqueues Gmail label changes to the `gmail_ops` worker, but the AI tools context built its SQS client without the `gmail_ops` queue URL, so the enqueue failed with "gmail_ops_queue is not configured" (after the earlier token fix). Wires `GMAIL_OPS_QUEUE` (optional env) onto the SQS client in `build_context`, and provisions it in the ai-tools infra from the email-service stack's gmail-ops queue (name as the env var, arn added to `queueArns` for send permission).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
