---
pr: 13287
title: "fix(teammates): stamp OpenAI and Gemini brain calls on their wake"
date: 2026-12-03
area: "teammates"
crates:
  - "agent_harness_service"
  - "brain_gateway"
  - "teammate_billing"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "crates/brain_gateway/AGENTS.md"
  - "crates/brain_gateway/Cargo.toml"
  - "crates/brain_gateway/src/domain/metering.rs"
  - "crates/brain_gateway/src/domain/ports.rs"
  - "crates/brain_gateway/src/domain/service.rs"
  - "crates/brain_gateway/src/domain/stream/test.rs"
  - "crates/brain_gateway/src/inbound/axum_router.rs"
  - "crates/brain_gateway/src/inbound/axum_router/test.rs"
  - "crates/teammate_billing/AGENTS.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/brain_bench.rs"
  - "services/agent_harness_service/src/brain_gateways.rs"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(teammates): stamp OpenAI and Gemini brain calls on their wake

[#13287](https://github.com/macro-inc/macro/pull/13287), merged 2026-12-03.

## Symptom

An agent teammate using OpenAI or Gemini could finish a wake that remained open in the ledger.

## Root cause

Only the Anthropic gateway read the wake header and stamped model calls. The other model gateway left no ledger evidence for the finish request.

## Fix

`brain_gateway` validates and traces the wake ID and records call start and end through `WakeStamps`. The harness implements that port using the teammate wake ledger.

## How it was found

Runtime telemetry recorded unknown wake completion after the harness reported `finished: false`.

## Prevention

`brain_gateway/src/inbound/axum_router/test.rs` covers the wake header and stamping behavior.

## Prior art

None found.
