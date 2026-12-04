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
source: backfilled
---

# fix(agent): introduce the Macro agent as a teammate, not a teammate

[#7808](https://github.com/macro-inc/macro/pull/7808), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The in-process Macro agent's system prompt said `You are Macro (a teammate)`, because the identity section (#6354) used the agent-session bot's own handle. Users reach it through `@macro`; `macro-new` only distinguishes it from the classic bot.

Adds `bot_id::mention_handle`, which maps `MACRO_NEW_BOT_ID` to `@macro`, and uses it when the harness builds the session's `AgentIdentity`.

Tested: `cargo test -p bot_id`, `cargo check -p agent_harness_service`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
