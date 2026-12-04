---
pr: 6710
title: "fix(agents): stop review-note sends from flushing the queue twice"
date: 2026-09-21
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/primitives/create-agent-changes.ts"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/features/block-agent/context/send-next.ts"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): stop review-note sends from flushing the queue twice

[#6710](https://github.com/macro-inc/macro/pull/6710), merged 2026-09-21.

## Symptom

Pressing Enter repeatedly after sending a composer message with queued review notes could stop the running turn and flush multiple queued prompts.

## Root cause

The composer left review notes queued, and its send-next guard only covered `stopping`. Speculating that the queue head had been sent moved the fold to `starting` before server confirmation.

## Fix

`AgentComposer.tsx` consumes and marks the notes sent before issuing the prompt that carries them. The composer holds send-next during both transitions, and `send-next.ts` checks the live turn before acting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
