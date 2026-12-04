---
pr: 12238
title: "fix(agents): let the Connect chip work while the agent is still running"
date: 2026-11-27
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentConnections.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentConnections.tsx"
  - "apps/web/src/features/block-agent/primitives/create-connector-continuation.test.ts"
  - "apps/web/src/features/block-agent/primitives/create-connector-continuation.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ConnectApp.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): let the Connect chip work while the agent is still running

[#12238](https://github.com/macro-inc/macro/pull/12238), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

The agent's "Connect GitHub" chip ignored clicks while the agent was still working on the reply that showed it.

## Fix

Connecting is gated only on who may connect; the busy-turn check now gates just the resume, which falls back to the existing "connected, send a message to continue" toast. A disabled chip is drawn faded instead of looking live.

## How it was found

_not recorded_

## Prevention

New tests (red on main, green here): the chip connects during a running turn without continuing it; the continuation connects while busy and asks the user to continue; a disabled chip carries the faded style. Targeted vitest suites pass (23), web type-check and biome clean.

## Prior art

_not recorded_
