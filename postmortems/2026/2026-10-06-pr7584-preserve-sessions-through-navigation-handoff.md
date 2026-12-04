---
pr: 7584
title: "fix(agents): preserve sessions through navigation handoff"
date: 2026-10-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/features/block-agent/context/pending-session.test.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): preserve sessions through navigation handoff

[#7584](https://github.com/macro-inc/macro/pull/7584), merged 2026-10-06.

## Symptom

A fast new agent prompt could lose its live session during navigation, and the
destination had to open a new session instance.

## Root cause

Prompt acceptance could release the last `AgentSession` reference before the destination
acquired one, dropping the session fold and ending the prompt trace.

## Fix

`apps/web/src/features/block-agent/context/pending-session.ts` holds a separate
navigation reference until the destination provider acquires the session. The registry
expires abandoned entries after five minutes and cleans up failed delivery.

## How it was found

A warm-start trace showed prompt acceptance and release at 180 ms and destination mount
at 223 ms.

## Prevention

`apps/web/src/features/block-agent/context/pending-session.test.tsx` covers either mount
order, failure, unmount, expiry, and late creation. `resolve-session-id.test.ts` covers
reference handoff.

## Prior art

None found.
