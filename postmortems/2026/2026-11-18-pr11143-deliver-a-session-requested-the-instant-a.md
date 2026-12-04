---
pr: 11143
title: "fix(macrod): deliver a session requested the instant a computer is ready"
date: 2026-11-18
area: "macrod"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_runtime_protocol"
  - "agent_session"
  - "coding-agent-worker"
  - "coding_agent_worker"
  - "document_storage_service"
  - "hosted_runtimes"
  - "sdk"
  - "webhook"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_runtime_protocol/src/domain/connection.rs"
  - "crates/agent_runtime_protocol/src/domain/schema/v0.rs"
  - "crates/agent_runtime_protocol/src/domain/schema/v0/test.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/position.rs"
  - "crates/coding_agent_worker/src/daemon/position/test.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/daemon/test/prompt_at_ready.rs"
  - "crates/coding_agent_worker/src/dispatch.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session.rs"
  - "crates/coding_agent_worker/src/outbound/link.rs"
  - "crates/coding_agent_worker/src/outbound/stream.rs"
  - "crates/coding_agent_worker/src/outbound/stream/test.rs"
  - "crates/coding_agent_worker/src/runtime.rs"
  - "crates/coding_agent_worker/src/runtime/test.rs"
  - "crates/coding_agent_worker/src/trigger.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "crates/hosted_runtimes/src/domain/operator/test/data_disk.rs"
  - "crates/webhook/AGENTS.md"
  - "crates/webhook/README.md"
  - "crates/webhook/src/domain/stream.rs"
  - "crates/webhook/src/domain/stream/test.rs"
  - "crates/webhook/src/inbound/kafka_stream_consumer.rs"
  - "crates/webhook/src/inbound/stream_router.rs"
  - "crates/webhook/src/inbound/stream_router/test.rs"
  - "packages/sdk/README.md"
  - "services/agent_harness_service/src/computers.rs"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/coding-agent-worker/src/protocol/generated.ts"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(macrod): deliver a session requested the instant a computer is ready

[#11143](https://github.com/macro-inc/macro/pull/11143), merged 2026-11-18.

## Symptom

A prompt sent as soon as a new computer reported Ready could time out after three minutes.

## Root cause

The runtime connection made the computer Ready and bound its first agent, but the daemon could still be sleeping between roster polls. The first trigger stream had no replay to recover a request emitted during that gap.

## Fix

The runtime registry sends `AgentsChanged` to supporting daemons when binding an agent. The trigger stream supports cursor replay, and the worker resumes from a remembered position while deduplicating deliveries.

## How it was found

A provisioning bench reproduced a prompt being lost immediately after Ready.

## Prevention

`crates/agent_harness/src/outbound/runtime_registry/test.rs` and `crates/coding_agent_worker/src/daemon/position/test.rs` cover binding notification and resume state.

## Prior art

None found.
