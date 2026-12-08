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
source: enriched
---

# fix(agent-harness): warn when a runtime never opens a requested session

[#10510](https://github.com/macro-inc/macro/pull/10510), merged 2026-11-12.

## Symptom

A runtime-backed session request could time out without a warning that the agent's
machine had failed to open it.

## Root cause

 `BrokerExternalSessionRequests` logged its answer deadline at info level.

## Fix

`services/agent_harness_service/src/external_session_requests.rs` logs the timeout at
warning level. The log includes the wait duration and session, bot, and lookup context.

## How it was found

An end-to-end run with a broken runtime trigger exposed the missing warning.

## Prevention

No new regression test added.

## Prior art

None found.
