---
pr: 12923
title: "fix(brain_gateway): meter long and cancelled answers, close request policy gaps"
date: 2026-12-01
area: "brain_gateway"
crates:
  - "agent"
  - "agent_harness_service"
  - "brain_gateway"
paths:
  - "crates/agent/src/model/metering_http.rs"
  - "crates/agent/src/model/metering_http/passthrough/test.rs"
  - "crates/brain_gateway/AGENTS.md"
  - "crates/brain_gateway/src/domain.rs"
  - "crates/brain_gateway/src/domain/notices.rs"
  - "crates/brain_gateway/src/domain/notices/test.rs"
  - "crates/brain_gateway/src/domain/request.rs"
  - "crates/brain_gateway/src/domain/request/test.rs"
  - "crates/brain_gateway/src/domain/service.rs"
  - "crates/brain_gateway/src/domain/stream.rs"
  - "crates/brain_gateway/src/domain/stream/test.rs"
  - "crates/brain_gateway/src/inbound/axum_router/test.rs"
  - "crates/brain_gateway/src/outbound/google.rs"
  - "crates/brain_gateway/src/outbound/openai.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(brain_gateway): meter long and cancelled answers, close request policy gaps

[#12923](https://github.com/macro-inc/macro/pull/12923), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Review of the OpenAI brain gateway (#12675) found answers whose usage was lost, and request shapes that slipped past its policy.

## Fix

- The SSE usage decoder in `crates/agent` keeps only an event's structure: the text of a JSON string past 1 KiB is dropped as it streams by. A terminal event that repeats a long answer (`response.completed`) now parses for its usage instead of crossing the 1 MiB event bound and leaving the call unmetered. This applies to `MeteredHttpClient` too; it never reads content.
- The provider call and the reading of its answer run on a task of the host's tracker. A caller that cancels a non-streaming call before its body arrives still has it metered (the read is bounded by the ten-minute drain).
- The stream pump notices a closed caller while the provider is quiet, and treats a caller that leaves a chunk unread for five minutes as hung up: its notices go back and the rest is drained for usage.
- OpenAI reads, including the wait for the response head, time out with the five-minute stream idle bound.
- Untyped input items with no `role` (item references with `type` omitted or null) are refused, and the function-only tool rule also applies to the `tools` of any input item.
- Screen notices are never put after a final `compaction_trigger`; they wait for the next request.
- Shutdown still waits 30 s for brain tasks: the service's ECS stop timeout is 120 s, so a ten-minute drain cannot be covered; a drain cut by shutdown leaves its journal row without an outcome, as `/brain/anthropic` does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
