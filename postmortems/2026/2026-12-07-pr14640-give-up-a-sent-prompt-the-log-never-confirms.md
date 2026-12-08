---
pr: 14640
title: "fix(agents): give up a sent prompt the log never confirms"
date: 2026-12-07
area: "agents"
crates:
  - "web"
paths:
  - "docs/agent-guide/ai-chat.md"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/components/undelivered-prompt-status.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/agent-session/prompt-delivery.ts"
  - "apps/web/src/lib/core/agent-session/prompt-telemetry.ts"
severity: user-facing
source: written
---

# fix(agents): give up a sent prompt the log never confirms

[#14640](https://github.com/macro-inc/macro/pull/14640), merged 2026-12-07.

## Symptom

A prompt sent while the session's local runtime was disconnected stayed at the
bottom of the transcript with "Sending" under it until the tab reloaded. The
session read as busy, so Stop sent `session/cancel` to an idle server.

## Root cause

The harness forwarded the prompt over Redis pub/sub to a harness no replica
held, answered `sent`, and every replica dropped it. The web client keeps a
speculated prompt until the log confirms it or the client retracts it. Nothing
retracted a prompt answered as sent, so the fold replayed it after every
confirmed row and its turn stayed `starting`.

## Fix

`PromptDelivery` follows each prompt answered as sent, speculated or not,
until the log confirms it. It gives the prompt up when a later non-control turn is confirmed or the
stall window passes: it rereads the log (bounded), retracts the speculation, and shows
the prompt at the transcript's foot as not delivered, with Retry and Dismiss.
A late confirmation clears it. The server-side drop is fixed separately.

## How it was found

Traces of the stuck prompt: the web prompt span ended `stalled` with no
confirmation, and the harness spans showed the forward and the drop.

## Prevention

Unit tests in `AgentSession.test.ts` cover both triggers, a model change
confirmed first, a late confirmation, and a prompt sent before the load.

## Prior art

- [#9310](https://github.com/macro-inc/macro/pull/9310): a control speculation
  the live feed never settled. Reread the log, then retract. This fix follows
  the same reread-then-retract path for prompts.
- [#6710](https://github.com/macro-inc/macro/pull/6710): a speculated prompt
  moves the fold to `starting` before the server confirms. Guards must read
  the live turn. This is the same mechanism that held the turn open here.
