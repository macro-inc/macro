---
pr: 11896
title: "fix(email): parent backfill jobs on the trace that queued them"
date: 2026-11-23
area: "email"
crates:
  - "email_service"
  - "sqs_client"
paths:
  - ".agents/rules/observability.md"
  - "crates/sqs_client/src/email/trace_context.rs"
  - "services/email_service/src/pubsub/backfill/process.rs"
  - "services/email_service/src/pubsub/backfill/process/test.rs"
severity: user-facing
source: enriched
---

# fix(email): parent backfill jobs on the trace that queued them

[#11896](https://github.com/macro-inc/macro/pull/11896), merged 2026-11-23.

## Symptom

Email backfill jobs appeared as separate root traces instead of joining the request that queued them.

## Root cause

`process_message` adopted the parent inside an already-entered instrumented span. OpenTelemetry rejected the late parent assignment.

## Fix

`services/email_service/src/pubsub/backfill/process.rs` creates the span, adopts the queued trace context, and only then instruments the work. The span records receive and message metadata and logs failures inside it.

## How it was found

Observed backfill spans appeared as separate traces despite a queued trace parent.

## Prevention

`services/email_service/src/pubsub/backfill/process/test.rs` verifies the exported job span's trace relationship.

## Prior art

- [#11712](https://github.com/macro-inc/macro/pull/11712): Fixed the same late parent assignment in the contacts worker.
