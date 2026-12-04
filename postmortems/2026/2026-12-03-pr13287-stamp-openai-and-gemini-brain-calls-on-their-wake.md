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
source: backfilled
---

# fix(teammates): stamp OpenAI and Gemini brain calls on their wake

[#13287](https://github.com/macro-inc/macro/pull/13287), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The harness learns of an agent teammate's wake from the stamps its model calls leave. Only the Anthropic gateway read the wake header (`x-macro-agent-session-id`). On an OpenAI or Gemini model, a wake's calls left no stamp. So when the runtime finished the wake, the harness answered `finished: false`, the runtime recorded `agent.wake.finish.outcome=unknown`, and the wake never closed in the ledger.

## Fix

- `brain_gateway` reads the wake header. A header that names no wake gets a 400, the same rule and words as the Anthropic gateway. The id goes on the call's span as `agent.wake.id`.
- Each call is stamped on its wake at its start and again when its answer ends, through a new `WakeStamps` port. The end stamp runs on the gateway's task tracker, in the call's span.
- The harness backs the port with the same teammate wake ledger the Anthropic gateway stamps (`brain_gateways::LedgerWakes`). The brain bench keeps no wakes (`NoWakeStamps`).
- New tests:
  - A call naming its wake is stamped twice.
  - A call naming none is not stamped.
  - A header naming no wake is refused without reaching the provider.
- The `AGENTS.md` files for `brain_gateway`, `teammate_billing` and `agent_harness_service` are updated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
