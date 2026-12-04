---
pr: 7808
title: "fix(agent): introduce the Macro agent as a teammate, not a teammate"
date: 2026-10-09
area: "agent"
crates:
  - "agent_harness_service"
  - "bot_id"
paths:
  - "crates/bot_id/src/lib.rs"
  - "crates/bot_id/src/test.rs"
  - "services/agent_harness_service/src/containers.rs"
severity: user-facing
source: enriched
---

# fix(agent): introduce the Macro agent as a teammate, not a teammate

[#7808](https://github.com/macro-inc/macro/pull/7808), merged 2026-10-09.

## Symptom

The in-process agent's system prompt introduced it with its internal handle rather than the handle users type.

## Root cause

The harness built `AgentIdentity` from the agent-session bot's own handle.

## Fix

`bot_id::mention_handle` maps the agent-session bot to the public mention handle. The harness uses that value in its identity prompt.

## How it was found

_not recorded_

## Prevention

`crates/bot_id/src/test.rs` checks the mapping.

## Prior art

- [#6354](https://github.com/macro-inc/macro/pull/6354): added the prompt identity section that used the internal handle.
