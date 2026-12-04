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
source: backfilled
---

# fix(agents): allow consecutive optimistic force-sends of queued prompts

[#8974](https://github.com/macro-inc/macro/pull/8974), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

With several prompts queued, force-sending them one after another did not work: once the first Steer or Send next showed its prompt as sent, the turn read `starting`, so Steer was hidden, Send next was disabled, and any press that got through was dropped until the log confirmed the first prompt. Three force-sends needed three waits.

MACRO-01a1792e-e148-7fe9-8a93-b0504b00277a

## Fix

Steer and Send next now share one client-side pipeline (`context/steer.ts`). Each press applies at once and its steer request waits its turn:

```
press A ─ expect(A) ─ row gone, A pending ─┐
press B ─ expect(B) ─ row gone, B pending  │  backlog [A, B, C]
press C ─ expect(C) ─ row gone, C pending ─┘
                                            POST steer A
            A leaves the server queue ───▶  POST steer B
            B leaves the server queue ───▶  POST steer C
steer refused ─▶ retract + row back as "Not sent" (still queued); the next one steers
```

The server's steer moves an entry to the front and cancels the running turn. Sending B's steer before A has left the queue would put B ahead of A and run the transcript backwards, so the client holds each steer until the previous entry is no longer in the server queue (the gateway's queue snapshot is the reconciliation signal).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentComposer.test.tsx`
- `apps/web/src/features/block-agent/context/steer.test.ts`

## Prior art

_not recorded_
