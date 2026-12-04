---
pr: 10510
title: "fix(agent-harness): warn when a runtime never opens a requested session"
date: 2026-11-12
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/external_session_requests.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): warn when a runtime never opens a requested session

[#10510](https://github.com/macro-inc/macro/pull/10510), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A session created for an agent that runs on its own machine (macrod, including Macro computers) waits up to three minutes for that machine to open it. When the machine never opens it, the request fails with "this agent's machine did not open the session", and the only server-side trace was an INFO line. While debugging #10186's end-to-end run, a broken trigger path to macrod looked like a silent hang for that reason.

## Fix

`BrokerExternalSessionRequests` logs the timeout at WARN, with the session id, the bot id, the time it waited and the last lookup error.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
