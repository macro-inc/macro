---
pr: 9910
title: "fix(agents): stop showing program errors on failed workspace activity"
date: 2026-11-05
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): stop showing program errors on failed workspace activity

[#9910](https://github.com/macro-inc/macro/pull/9910), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A failed code execution in agent chat expanded to the program's raw error, such as `TypeError: x is not a function`. That text is written for the agent, which reads it and retries. To the person watching it is noise.

## Fix

- Keep the failed "Workspace activity" row and its status label (Failed, Cancelled, Timed out).
- Drop the expandable error body, so the row no longer has a disclosure.

The agent still receives the error in its tool result.

Macro agent session: https://macro.com/app/agent/45afa24a-b52a-5d3e-a80d-3106aaee1a93

MACRO-4749

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
