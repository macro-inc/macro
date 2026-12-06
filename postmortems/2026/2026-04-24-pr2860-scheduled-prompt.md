---
pr: 2860
title: "fix(ai): Scheduled prompt"
date: 2026-04-24
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/scheduled_action/src/outbound/inprocess_executor/agent_task.rs"
  - "test.md"
severity: user-facing
source: enriched
---

# fix(ai): Scheduled prompt

[#2860](https://github.com/macro-inc/macro/pull/2860), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

The scheduled task prompt assembled in `run_tool_loop` did not explain that the automation had already triggered the agent.

## Fix

`agent_task.rs` adds `SCHEDULED_AGENT_PROMPT` to the assembled prompt. It instructs the agent to disregard timing and trigger instructions during the current run.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
