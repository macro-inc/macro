---
pr: 7771
title: "fix(agent): raise the default turn limit from 16 to 200"
date: 2026-10-08
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/agent_loop.rs"
severity: user-facing
source: backfilled
---

# fix(agent): raise the default turn limit from 16 to 200

[#7771](https://github.com/macro-inc/macro/pull/7771), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

In-memory harness sessions were hitting "max turns exceeded" after 16 consecutive tool calls. `AgentLoop::new` seeds `max_turns` from this constant and nothing on the harness path calls `with_max_turns`, so the default was the effective ceiling for every harness chat.

## Fix

`DEFAULT_MAX_TURNS` in `crates/agent/src/agent_loop.rs` goes from 16 to 200.

## How it was found

_not recorded_

## Prevention

`cargo check -p agent` passes. No behavior to exercise in a browser beyond longer chats no longer terminating early.

## Prior art

_not recorded_
