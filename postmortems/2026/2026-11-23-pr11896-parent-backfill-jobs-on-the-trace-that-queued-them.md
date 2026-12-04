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
source: backfilled
---

# fix(email): parent backfill jobs on the trace that queued them

[#11896](https://github.com/macro-inc/macro/pull/11896), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Every email backfill job showed up as its own root trace instead of joining the request that queued it ([task](https://macro.com/app/task/01a2094a-321a-7207-8fb8-6751c5435136)). `process_message` called `trace_context::adopt(&Span::current(), ..)` inside the span that `#[tracing::instrument]` had already entered. tracing-opentelemetry 0.32 starts the OTel span on first enter, and after that `set_parent` returns `AlreadyStarted`, which `adopt` discards. The contacts worker hit the same thing and fixed it in #11712.

## Fix

- `pubsub/backfill/process.rs`: `email.backfill.process` is now built by hand. It is created with `parent: None`, the message's `traceparent` is adopted, and then the work runs under it with `.instrument(span)`. It also records `message_id` and `receive_count`. A failure is logged inside the span (`error = ?error`), so the span is still marked failed, as `instrument(err)` did before.
- `process/test.rs`: two tests.
  - A job queued from a traced span runs in that trace: the job span's parent is the sender, and a child span's parent is the job span. This test fails on the old shape (different trace id).
  - An untraced failed job is a root span, even under an unrelated ambient span, and its status is Error.
- `sqs_client::email::trace_context::adopt`: the doc now says to call it before the span starts.
- `.agents/rules/observability.md`: one bullet on when a Rust span can still take a remote parent.
- Checked the other callers of `trace_context::adopt` and of `set_parent`/`adopt` on an extracted context. The Outlook mailbox spans, the CRM outbox publish, the CRM policy and preview workers, WhatsApp, external_chat, access_requests, kafka_util, code_execution egress and the agent/MCP propagation all set the parent before entering. None of them has this bug.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
