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
source: backfilled
---

# fix(agents): stop review-note sends from flushing the queue twice

[#6710](https://github.com/macro-inc/macro/pull/6710), merged 2026-09-21.

## Symptom

In the native agent review UI, after queuing line notes and sending a composer message, spamming Enter queued the review, stopped the running turn, and flushed the queue more than once.

## Root cause

Two cooperating gaps:

1. **Composer send did not take queued notes.** The typed message went out as one prompt and the notes stayed on the dock (or were posted as a second prompt from **Send to agent**). While a turn was already running, that second prompt sat in the server queue.

2. **`sendNext` was only gated on `turn === 'stopping'`.** Empty Enter with a queued prompt stops the current turn and speculates the queue head as sent. That speculation predicts the cancel and moves the fold `stopping → starting`, so the gate dropped immediately. A second Enter inside the fold worker's round trip posted another stop and flushed the next head.

## Fix

- Take queued notes into the **same** composer prompt and mark them sent before the prompt is issued, so a second Enter cannot post them again.
- Hold send-next while the turn reads `starting` as well as `stopping`. `sendNext` itself also refuses while `AgentSession.currentTurn()` is `starting`, which is ahead of the fold's reactive report.
- **Send to agent** on the dock uses the same consume path, so a double-click posts once.



<div><a href="https://cursor.com/agents/bc-69597f78-6621-4c1c-b99b-12f3325f8a65?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-69597f78-6621-4c1c-b99b-12f3325f8a65&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
