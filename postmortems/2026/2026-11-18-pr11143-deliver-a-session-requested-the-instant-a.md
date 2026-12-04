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
source: backfilled
---

# fix(macrod): deliver a session requested the instant a computer is ready

[#11143](https://github.com/macro-inc/macro/pull/11143), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

The microvm team's bench found (thanks to them for the repro) that a prompt sent the moment a Macro computer reports Ready is lost.

macrod opens its agent-trigger stream only for agents bound to it. The control plane binds the computer's agent when macrod first connects its runtime, and that same connection is what makes the computer read Ready. macrod has usually already read its agents by then, found none, and gone to sleep for its 10 s poll. The composer's session request goes out on the trigger topic before any stream covers the agent, and the stream had no replay, so the request was never delivered. `POST /agent-sessions` then waited out `RUNTIME_ANSWER_TIMEOUT` (180 s) and failed. Even without the race, the first reply after Buy waited up to an extra 10 s.

## Fix

Both ends, so that neither the latency nor the loss depends on timing. Existing clients see exactly what they saw before; the new behaviour is opt-in for the new macrod.

1. **The control plane says when it binds.** `ToRuntimeMessage::AgentsChanged` goes down the existing runtime socket when recording a dial bound an agent (`HarnessPresence::connected` returns `ConnectionRecorded::AgentBound`, which the operator reports when it created a computer's default agent), and only to a runtime that listed `agents-changed` in the new `x-macro-runtime-accepts` dial header. Older macrods and the container runtime never receive it. macrod re-reads its agents and reopens the stream at once; the 10 s poll stays as the backstop.
2. **The stream replays from a cursor, on request.** The storage service keeps the last two minutes of events (up to 4,096, shared as `Arc`s so a resuming subscriber never copies envelopes under the publish lock). A client that asks `resume=true` and sends `Last-Event-ID` first receives the retained events minted from five seconds before that id on (except the cursor's own event), through the same filters and access checks, then live events. Replay goes by UUIDv7 mint time, because replicas consume the topics in their own order. Without `resume=true` the header is ignored, so a browser `EventSource` or the SDK's `listen()` reconnecting gets exactly the live stream it always got. An unreadable `Last-Event-ID` is ignored and logged, never a 400.
3. **macrod always resumes, once per event.** It keeps the id of the last event it saw and sends it on every open, with a floor minted before its runtime first dials on the first one. It remembers its last 4,096 handled event ids and skips repeats, so an event delivered twice prompts once. It also skips events minted before their agent was bound here (before the last agents read that did not list it, dated by the service's `Date` header so this machine's clock does not matter), so an agent re-bound from another runtime does not replay that runtime's triggers. It rewinds the next stream to the binding of any newly bound agent, keeping the rewind until a stream actually opens, so a request filtered out of the previous stream is still delivered.

Why both: the push alone narrows the window to the time it takes to reopen the stream, but a request published in that window would still be lost; the replay alone closes the loss but leaves the 10 s wait.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
