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
source: enriched
---

# fix(agents): let the Connect chip work while the agent is still running

[#12238](https://github.com/macro-inc/macro/pull/12238), merged 2026-11-27.

## Symptom

A connection chip shown during an agent reply looked clickable but ignored clicks until the agent became idle.

## Root cause

In `AgentConnections.tsx`, the busy check disabled connection itself along with continuing the turn, and the chip had no faded disabled treatment.

## Fix

The connection action checks eligibility independently. `create-connector-continuation.ts` skips resuming while busy and gives the existing prompt to continue, and `ConnectApp.tsx` styles unavailable actions.

## How it was found

A production browser report showed the GitHub chip unresponsive while the turn continued running tools.

## Prevention

`AgentConnections.test.tsx`, `create-connector-continuation.test.ts`, and `ConnectApp.test.tsx` cover busy connection, resume behavior, and styling.

## Prior art

None found.
