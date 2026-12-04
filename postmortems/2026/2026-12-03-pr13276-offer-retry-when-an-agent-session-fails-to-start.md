---
pr: 13276
title: "fix(desktop): offer Retry when an agent session fails to start"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.test.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.ts"
severity: user-facing
source: enriched
---

# fix(desktop): offer Retry when an agent session fails to start

[#13276](https://github.com/macro-inc/macro/pull/13276), merged 2026-12-03.

## Symptom

Sending a Home prompt without an API connection could open an agent startup error page with no Retry action.

## Root cause

The pending session create did not expose a way to rerun the operation after failure.

## Fix

The pending session can retry creation with the same ID and first prompt. `AgentSessionPane.tsx` and the agent block display Retry when the startup create failed.

## How it was found

A native desktop run with a disconnected fixture reproduced the startup dead end.

## Prevention

`apps/web/src/features/block-agent/context/pending-session.test.tsx` checks retry after a failed create.

## Prior art

None found.
