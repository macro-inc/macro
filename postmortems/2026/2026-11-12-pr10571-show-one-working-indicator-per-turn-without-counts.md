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
source: enriched
---

# fix(agents): show one working indicator per turn, without counts

[#10571](https://github.com/macro-inc/macro/pull/10571), merged 2026-11-12.

## Symptom

A running agent turn could display a live summary with a count, a separate counter, and a Running tools row at the same time.

## Root cause

The activity summarizer received the step total, and `AgentMessage` rendered a working row independently of the live line in `ToolGroup`.

## Fix

Remove the step count from the summary prompt and strip trailing model-added counts in `activity_summarizer.rs`. Render the live line as the sole working indicator when present and fall back to one Working row otherwise.

## How it was found

_not recorded_

## Prevention

`AgentMessage.test.tsx`, `ToolGroup.test.tsx`, and `WorkingLine.test.tsx` cover the indicators. `agent_session/src/outbound/activity_summarizer/test.rs` checks count removal.

## Prior art

None found.
