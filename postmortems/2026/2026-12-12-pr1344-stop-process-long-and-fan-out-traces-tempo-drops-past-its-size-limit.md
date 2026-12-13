---
pr: 1344
title: "fix(observability): stop process-long and fan-out traces Tempo drops past its size limit"
date: 2026-12-12
area: "observability"
crates:
  - "agent_session_realtime"
  - "activity"
  - "bots"
  - "crm"
  - "notification"
  - "soup_realtime"
  - "sqs_client"
  - "email_service"
paths:
  - "crates/ai/cloud_agents/bots/inbound/src/profile_consumer.rs"
  - "crates/ai/sessions/agent_session_realtime/core/src/service.rs"
  - "crates/aws/sqs_client/src/email/trace_context.rs"
  - "crates/aws/sqs_client/src/gmail.rs"
  - "crates/databases/crm/inbound/src/call_archived.rs"
  - "crates/notifications/notification/core/src/service/realtime.rs"
  - "crates/search/feeds/activity/core/src/realtime.rs"
  - "crates/search/feeds/activity/inbound/src/kafka_consumer.rs"
  - "crates/search/soup/soup_realtime/core/src/service.rs"
  - "services/email_service/src/backfill_outbox.rs"
  - "services/email_service/src/pubsub/inbox_sync/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/process/test.rs"
  - "rules/ast-grep/email-inbound-no-concrete-io.yml"
  - "rules/ast-grep-tests/email-inbound-no-concrete-io-test.yml"
  - "postmortems/2026/2026-12-12-pr1344-stop-process-long-and-fan-out-traces-tempo-drops-past-its-size-limit.md"
severity: internal
source: written
---

# fix(observability): stop process-long and fan-out traces Tempo drops past its size limit

[#1344](https://github.com/macro-inc/macro-internal/pull/1344).

## Symptom

The Grafana rule "Tempo discarded spans of traces above max_bytes_per_trace"
fired 44 times in five days, 200k to 640k spans per ten minutes; those traces
were cut off in Tempo.

## Root cause

Two shapes of unbounded trace. Long-lived consumer loops were
`#[tracing::instrument]`ed around the loop, so every message's spans joined one
trace as long as the process (agent session log fan-out about 25k spans,
activity Kafka consumer up to 95k, with no root ever exported). And a Gmail
history batch from one inbox lifecycle effect parented thousands of inbox sync
deliveries on the effect (7,739 deliveries, 87k spans, in one trace).

## Fix

No span around those loops; each message or round is its own trace, parented
on the producer's Kafka context when there is one. Batched inbox sync
notifications carry the effect's context as `tracelink`, and each delivery
links to it instead of joining its trace.

## How it was found

Datadog gets the same spans; grouping a day of spans by trace id and looking
up each large trace's root named the producers.

## Prevention

A test pins that a `tracelink` delivery starts its own linked trace. An
ast-grep rule for instrumented functions with a top-level loop matched too many
bounded pagination loops to enforce, so the rule stays prose
(`.agents/rules/observability.md`: one span per round, never one around the loop).

## Prior art

#11712 (contacts worker span around its poll loop), #10760 and #11239 (one span
per worker round), #11896 (backfill deliveries parent on the queued trace,
the design this keeps for single messages).
