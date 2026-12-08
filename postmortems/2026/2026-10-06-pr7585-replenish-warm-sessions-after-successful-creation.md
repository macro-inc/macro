---
pr: 7585
title: "fix(agents): replenish warm sessions after successful creation"
date: 2026-10-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/lib/queries/agent-session/warm.test.tsx"
  - "apps/web/src/lib/queries/agent-session/warm.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): replenish warm sessions after successful creation

[#7585](https://github.com/macro-inc/macro/pull/7585), merged 2026-10-06.

## Symptom

After the first warm agent session was used, subsequent Home or Agents conversations could start cold for five minutes.

## Root cause

The warm query cached a fresh null on consumption. An early refill could run before creation released the reservation and hit the owner's capacity limit.

## Fix

Call `replenishWarmAgentSession` after successful creation in `pending-session.ts`. In `queries/agent-session/warm.ts`, invalidate only an existing empty query and share in-flight preparation across mounted surfaces.

## How it was found

_not recorded_

## Prevention

`resolve-session-id.test.ts` and `queries/agent-session/warm.test.tsx` cover refill ordering, navigation, shared requests, failures, and reservation matching.

## Prior art

None found.
