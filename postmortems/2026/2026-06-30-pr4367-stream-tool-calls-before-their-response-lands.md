---
pr: 4367
title: "fix(chat): stream tool calls before their response lands (macro-2094)"
date: 2026-06-30
area: "chat"
crates: []
paths:
  - "rust/cloud-storage/agent/src/hook.rs"
  - "rust/cloud-storage/agent/src/model/router.rs"
severity: user-facing
source: backfilled
---

# fix(chat): stream tool calls before their response lands (macro-2094)

[#4367](https://github.com/macro-inc/macro/pull/4367), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Drives the agent's rig stream on its own task so a tool call is streamed to the client the moment the model emits it—before the (often slow) tool executes—instead of staying hidden until rig's next stream yield delivers it alongside the response, so tool calls now render in their pending state immediately and update with the response when execution finishes.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
