---
pr: 4322
title: "fix(email): wire gmail_ops_queue into mcp_service and DCS sqs clients"
date: 2026-06-24
area: "email"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/config.rs"
  - "rust/cloud-storage/document_cognition_service/src/main.rs"
  - "rust/cloud-storage/mcp_service/src/config.rs"
  - "rust/cloud-storage/mcp_service/src/context.rs"
severity: user-facing
source: backfilled
---

# fix(email): wire gmail_ops_queue into mcp_service and DCS sqs clients

[#4322](https://github.com/macro-inc/macro/pull/4322), merged 2026-06-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The AI email tools that enqueue Gmail label operations run inside the `mcp_service` and `document_cognition_service` binaries, which each build their own SQS client. Neither wired up the gmail_ops queue, so `UpdateThreadLabels` failed at the enqueue step with `gmail_ops_queue is not configured`. This adds the `GMAIL_OPS_QUEUE` config field to both services and passes it to their SQS clients. The var is already present in Doppler (dev + prd) for both projects.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
