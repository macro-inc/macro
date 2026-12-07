---
pr: 7562
title: "fix(agent-harness): say when a tool call waits for the owner; never leave a chat reply spinning"
date: 2026-10-06
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
paths:
  - "Cargo.lock"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/pending.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/lifecycle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/chat_reply.rs"
  - "crates/agent_harness/src/domain/service/test/quota.rs"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_harness/src/outbound/channel_announcer/test.rs"
  - "crates/agent_harness/src/outbound/tool_approvals.rs"
  - "crates/agent_harness/src/outbound/tool_approvals/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): say when a tool call waits for the owner; never leave a chat reply spinning

[#7562](https://github.com/macro-inc/macro/pull/7562), merged 2026-10-06.

## Symptom

An agent's channel reply stayed on Thinking… while waiting for the session owner and could remain there even after approval.

## Root cause

Held tool events were written directly to the journal, bypassing the harness fold. The final reply edit could also be rejected when it referenced entities the prompter could not open.

## Fix

Send held and settled events to the harness through `HeldToolCallObserver` and show the oldest wait in the thread. When access checks reject the final answer edit, have the channel announcer post a pointer to the session.

## How it was found

The PR body records a dev turn where approval was followed by a `Forbidden` reply edit.

## Prevention

Harness tests cover sequential waits, settlement after a turn ends, and the fallback after an answer edit is refused.

## Prior art

- [#7173](https://github.com/macro-inc/macro/pull/7173): introduced owner approval for tool calls that use the owner's access.
