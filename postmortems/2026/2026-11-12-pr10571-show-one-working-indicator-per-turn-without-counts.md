---
pr: 10571
title: "fix(agents): show one working indicator per turn, without counts"
date: 2026-11-12
area: "agents"
crates:
  - "agent_session"
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.tsx"
  - "apps/web/src/features/block-agent/ui/WorkingLine.test.tsx"
  - "apps/web/src/features/block-agent/ui/WorkingLine.tsx"
  - "crates/agent_session/src/outbound/activity_summarizer.rs"
  - "crates/agent_session/src/outbound/activity_summarizer/test.rs"
  - "crates/agent_session/src/outbound/activity_summarizer_prompt.md"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): show one working indicator per turn, without counts

[#10571](https://github.com/macro-inc/macro/pull/10571), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A running turn showed three working signals at once: a live line with a count ("Searching your workspace (7)…"), a separate step counter beside it, and a "Running tools" row under it.

## Fix

- **Server:** the live-line prompt forbids counts and no longer receives the step total. A trailing "(N)" the model adds anyway is dropped before the line is sent.
- **Web:**
  - The live line carries no step count.
  - When it shows on the newest run, it is the turn's only working indicator, so the separate working row is hidden.
  - Without a live line, the turn shows a single **Working** row.
  - The settled **Used N tools** summary is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/ui/ToolGroup.test.tsx`
- `apps/web/src/features/block-agent/ui/WorkingLine.test.tsx`

## Prior art

_not recorded_
