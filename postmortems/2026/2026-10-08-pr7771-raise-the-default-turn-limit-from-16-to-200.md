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
source: enriched
---

# fix(agent): raise the default turn limit from 16 to 200

[#7771](https://github.com/macro-inc/macro/pull/7771), merged 2026-10-08.

## Symptom

In-memory agent sessions could stop after 16 consecutive tool calls with a
max-turns-exceeded error.

## Root cause

`AgentLoop::new` initialized its turn budget from `DEFAULT_MAX_TURNS`, and the harness
path did not override it.

## Fix

`crates/agent/src/agent_loop.rs` raises the default from 16 to 200 turns. Callers that
set an explicit budget continue to use it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
