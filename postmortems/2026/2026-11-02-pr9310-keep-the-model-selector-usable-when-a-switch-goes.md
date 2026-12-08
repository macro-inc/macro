---
pr: 9310
title: "fix(agents): keep the model selector usable when a switch goes unconfirmed"
date: 2026-11-02
area: "agents"
crates:
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/configure-session-model.ts"
  - "apps/web/src/features/block-agent/context/confirm-session-control.test.ts"
  - "apps/web/src/features/block-agent/context/confirm-session-control.ts"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "crates/folds/agent_fold/src/domain/speculation/test.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): keep the model selector usable when a switch goes unconfirmed

[#9310](https://github.com/macro-inc/macro/pull/9310), merged 2026-11-02.

## Symptom

The agent model picker could stay disabled after a model switch during sandbox wake, even after reporting a confirmation timeout.

## Root cause

The live feed missed the runtime's configuration response, leaving the optimistic control action unsettled. The timeout rejected its promise without retracting the speculation.

## Fix

`confirm-session-control.ts` refreshes an unanswered control from the session log and retracts it if confirmation still fails. `AgentSession.ts` makes callers await the in-flight resync and processes refreshes requested during it.

## How it was found

Session logs showed the runtime answered promptly, and replay of those frames settled the change.

## Prevention

`confirm-session-control.test.ts`, `AgentSession.test.ts`, and `crates/folds/agent_fold/src/domain/speculation/test.rs` cover confirmation recovery, resync, and frame replay.

## Prior art

None found.
