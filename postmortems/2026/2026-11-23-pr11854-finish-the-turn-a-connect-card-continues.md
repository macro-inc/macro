---
pr: 11854
title: "fix(agent_harness): finish the turn a connect card continues"
date: 2026-11-23
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/app_connections.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/notifications.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/action_history.rs"
  - "crates/agent_session/src/domain/action_history/test.rs"
severity: user-facing
source: enriched
---

# fix(agent_harness): finish the turn a connect card continues

[#11854](https://github.com/macro-inc/macro/pull/11854), merged 2026-11-23.

## Symptom

Connecting an app from an agent session's card could leave the follow-up turn waiting for a bot approval.

## Root cause

The notification-only continuation recorded a system prompter even when it only continued the owner's turn that offered the connection.

## Fix

The harness recognizes matching app-connected wakes and runs them as a Program continuation for the owner. Delivery and replay carry the continuation state across interruption.

## How it was found

Development QA inspected the session log and found the continuation held for bot approval.

## Prevention

`agent_harness/src/domain/service/test/notifications.rs` covers owner continuations and resumed delivery.

## Prior art

None found.
