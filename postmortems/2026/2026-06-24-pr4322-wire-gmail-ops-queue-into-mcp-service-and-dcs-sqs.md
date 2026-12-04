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
source: enriched
---

# fix(email): wire gmail_ops_queue into mcp_service and DCS sqs clients

[#4322](https://github.com/macro-inc/macro/pull/4322), merged 2026-06-24.

## Symptom

The AI email tool `UpdateThreadLabels` failed to enqueue work with `gmail_ops_queue is not configured`.

## Root cause

`mcp_service` and `document_cognition_service` each assembled an SQS client without supplying the Gmail operations queue.

## Fix

Add `GMAIL_OPS_QUEUE` to both service config types. Pass the value to the SQS builders in the MCP service context and cognition service `main.rs`.

## How it was found

The PR body records the enqueue error.

## Prevention

No new regression test added.

## Prior art

None found.
