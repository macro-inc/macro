---
pr: 8974
title: "fix(agents): allow consecutive optimistic force-sends of queued prompts"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-queue-controller.ts"
  - "apps/web/src/features/block-agent/context/send-next.ts"
  - "apps/web/src/features/block-agent/context/steer.test.ts"
  - "apps/web/src/features/block-agent/context/steer.ts"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): allow consecutive optimistic force-sends of queued prompts

[#8974](https://github.com/macro-inc/macro/pull/8974), merged 2026-10-28.

## Symptom

With several agent prompts queued, the first force-send temporarily disabled or blocked subsequent force-sends.

## Root cause

The individual Steer and Send next handlers treated the first optimistic send's starting state as a reason to reject another request. The server's front-of-queue insertion also required requests to be serialized.

## Fix

`context/steer.ts` combines both paths in `createSteering`. Each action updates the UI optimistically, but dispatch waits for the preceding queued entry to leave the server queue, and rejected requests restore their row.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/context/steer.test.ts` covers the serialized optimistic backlog, and `component/AgentComposer.test.tsx` updates composer coverage.

## Prior art

- [#6710](https://github.com/macro-inc/macro/pull/6710): Addressed duplicate queue flushing from another agent prompt action.
