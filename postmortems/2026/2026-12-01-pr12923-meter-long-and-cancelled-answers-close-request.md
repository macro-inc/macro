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
source: enriched
---

# fix(brain_gateway): meter long and cancelled answers, close request policy gaps

[#12923](https://github.com/macro-inc/macro/pull/12923), merged 2026-12-01.

## Symptom

The brain gateway could lose usage for long or canceled answers and accept request shapes outside its policy.

## Root cause

The SSE decoder buffered full event string content before parsing usage, and canceling a non-streaming caller could end upstream reading. Request validation did not apply all checks consistently.

## Fix

`metering_http.rs` bounds buffered string content while retaining the event structure needed for usage. The brain gateway tracks upstream reads through caller cancellation, applies idle deadlines, and tightens request validation.

## How it was found

Review of #12675 identified missing usage and missed validation cases.

## Prevention

`crates/agent/src/model/metering_http/passthrough/test.rs` and the `crates/brain_gateway/src/domain/` stream, request, and notice tests plus `inbound/axum_router/test.rs` cover those paths.

## Prior art

- [#12675](https://github.com/macro-inc/macro/pull/12675): Introduced the brain gateway paths under review.
